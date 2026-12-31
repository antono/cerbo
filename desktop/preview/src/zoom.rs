//! A picture or a diagram over the whole window, to zoom and move. Drawings
//! are drawn again at every size, so they stay sharp.

mod stage;

use crate::image::MAX_SIDE;
use crate::zoom_math::{STEP, View, centred, fit, percent, pinched, wheel_factor, zoom_at};
use adw::prelude::*;
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AreaCx, icons};
use cerbo_ui_markdown::{DiagramStyle, Drawing, ImageSource, diagram_svg, load_picture};
use gtk::{gdk, glib};
use relm4::{Component, ComponentParts, ComponentSender};
use stage::{Layer, Stage};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// One notch of a wheel, in the pixels a browser gives it.
const NOTCH: f64 = 100.0;
/// A drawing is drawn again when the view rests this long.
const REST: Duration = Duration::from_millis(80);

pub struct Zoom {
    cx: AreaCx,
    stage: Stage,
    title: gtk::Label,
    pages: gtk::Stack,
    percent: gtk::Label,
    /// Counts what was opened: late answers are for another content.
    number: u64,
    content: Option<Content>,
    redraw_waits: bool,
    drawing: bool,
    /// What had the focus before.
    before: Option<gtk::Widget>,
}

#[derive(Clone)]
pub enum Content {
    Picture(gdk::Texture, (f64, f64)),
    Drawing(Drawing),
}

impl std::fmt::Debug for Content {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.size())
    }
}

impl Content {
    fn size(&self) -> (f64, f64) {
        match self {
            Content::Picture(_, size) => *size,
            Content::Drawing(drawing) => drawing.size(),
        }
    }
}

#[derive(Debug)]
pub enum Msg {
    /// The picture and its description.
    Picture(ImageSource, String),
    Svg(String, String),
    /// The source of a Mermaid diagram.
    Diagram(String),
    Loaded(u64, Result<Content, String>),
    /// By this factor, at this point or in the middle.
    By(f64, Option<(f64, f64)>),
    Move(f64, f64),
    /// By this factor, from the first point between two fingers to the second.
    Pinch(f64, (f64, f64), (f64, f64)),
    Fit,
    ActualSize,
    /// In, at this point, or back to all of it.
    Toggle((f64, f64)),
    Resized,
    Redraw,
    Drawn(u64, Option<Layer>),
    Close,
}

impl Component for Zoom {
    type Init = AreaCx;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = gtk::Overlay;
    type Widgets = ();

    fn init_root() -> Self::Root {
        gtk::Overlay::builder()
            .name("zoom-viewer")
            .css_classes(["zoom-viewer"])
            .accessible_role(gtk::AccessibleRole::Dialog)
            .visible(false)
            .build()
    }

    fn init(cx: AreaCx, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let input = sender.input_sender().clone();
        let stage = Stage::new("zoom-stage", move || input.emit(Msg::Resized));
        let spinner = adw::Spinner::builder().width_request(32).height_request(32).build();
        spinner.set_halign(gtk::Align::Center);
        let failed = adw::StatusPage::builder()
            .name("zoom-problem")
            .icon_name(icons::PICTURE)
            .title("Cannot Show This Picture")
            .description("Its file is missing or is no picture that Cerbo can read.")
            .build();
        failed.upcast_ref::<gtk::Widget>().set_accessible_role(gtk::AccessibleRole::Alert);
        let pages = gtk::Stack::new();
        pages.add_named(&stage, Some("stage"));
        pages.add_named(&spinner, Some("loading"));
        pages.add_named(&failed, Some("problem"));
        root.set_child(Some(&pages));

        let bar = gtk::Box::builder().css_classes(["osd", "toolbar", "zoom-bar"]).build();
        bar.set_halign(gtk::Align::Center);
        bar.set_valign(gtk::Align::End);
        bar.set_margin_bottom(24);
        let press = |button: &gtk::Button, msg: fn() -> Msg| {
            let input = sender.input_sender().clone();
            button.connect_clicked(move |_| input.emit(msg()));
        };
        let out = icon_button("zoom-out", icons::ZOOM_OUT, "Zoom Out (−)");
        press(&out, || Msg::By(1.0 / STEP, None));
        let percent = gtk::Label::builder().name("zoom-percent").css_classes(["numeric"]).width_chars(5).build();
        let larger = icon_button("zoom-in", icons::ZOOM_IN, "Zoom In (+)");
        press(&larger, || Msg::By(STEP, None));
        let whole = icon_button("zoom-fit", icons::ZOOM_FIT, "Fit to Screen (0)");
        press(&whole, || Msg::Fit);
        let actual = icon_button("zoom-actual", icons::ZOOM_RESET, "Actual Size (1)");
        press(&actual, || Msg::ActualSize);
        let close = icon_button("zoom-close", icons::CLOSE, "Close (Esc)");
        press(&close, || Msg::Close);
        let widgets: [&gtk::Widget; 6] = [
            out.upcast_ref(),
            percent.upcast_ref(),
            larger.upcast_ref(),
            whole.upcast_ref(),
            actual.upcast_ref(),
            close.upcast_ref(),
        ];
        widgets.iter().for_each(|w| bar.append(*w));
        root.add_overlay(&bar);

        // Only for assistive technology: it names the dialog.
        let title = gtk::Label::builder().visible(false).build();
        root.add_overlay(&title);
        root.update_relation(&[gtk::accessible::Relation::LabelledBy(&[title.upcast_ref()])]);

        connect_pointer(&stage, sender.input_sender());
        connect_keys(&root, &stage, sender.input_sender());
        let model = Zoom {
            cx,
            stage,
            title,
            pages,
            percent,
            number: 0,
            content: None,
            redraw_waits: false,
            drawing: false,
            before: None,
        };
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, root: &Self::Root) {
        match msg {
            Msg::Picture(source, title) => {
                let number = self.open(&title, root);
                let input = sender.input_sender().clone();
                relm4::spawn_local(async move { input.emit(Msg::Loaded(number, load(source).await)) });
            }
            Msg::Svg(svg, title) => {
                let number = self.open(&title, root);
                read_drawing(number, sender.input_sender(), move || Ok(svg));
            }
            Msg::Diagram(source) => {
                let number = self.open("Diagram", root);
                let style = DiagramStyle::current();
                read_drawing(number, sender.input_sender(), move || diagram_svg(&source, &style));
            }
            Msg::Loaded(number, _) if number != self.number => {}
            Msg::Loaded(_, Ok(content)) => {
                let texture = match &content {
                    Content::Picture(texture, _) => Some(texture.clone()),
                    Content::Drawing(_) => None,
                };
                self.stage.set_content(content.size(), texture);
                self.content = Some(content);
                self.pages.set_visible_child_name("stage");
                self.stage.grab_focus();
                self.fit(&sender);
            }
            Msg::Loaded(_, Err(e)) => {
                eprintln!("Error: a picture to enlarge: {e}");
                self.pages.set_visible_child_name("problem");
            }
            Msg::By(factor, at) => {
                let (w, h) = self.stage.room();
                self.show(zoom_at(self.stage.view(), factor, at.unwrap_or((w / 2.0, h / 2.0))), &sender);
            }
            Msg::Move(x, y) => {
                let view = self.stage.view();
                self.show(View { x: view.x + x, y: view.y + y, ..view }, &sender);
            }
            Msg::Pinch(factor, from, to) => self.show(pinched(self.stage.view(), factor, from, to), &sender),
            Msg::Fit | Msg::Resized => self.fit(&sender),
            Msg::ActualSize => {
                if let Some(content) = &self.content {
                    self.show(centred(content.size(), self.stage.room(), 1.0), &sender);
                }
            }
            Msg::Toggle(at) => {
                let Some(content) = &self.content else { return };
                let (view, whole) = (self.stage.view(), fit(content.size(), self.stage.room()));
                let is_whole = (view.scale - whole.scale).abs() < 0.01;
                self.show(if is_whole { zoom_at(view, 2.0, at) } else { whole }, &sender);
            }
            Msg::Redraw => {
                self.redraw_waits = false;
                self.redraw(&sender);
            }
            Msg::Drawn(number, layer) => {
                self.drawing = false;
                if number == self.number
                    && let Some(layer) = layer
                {
                    self.stage.add_layer(layer);
                }
                // The view may have moved on meanwhile.
                self.redraw(&sender);
            }
            Msg::Close => self.close(root),
        }
    }
}

impl Zoom {
    fn open(&mut self, title: &str, root: &gtk::Overlay) -> u64 {
        self.number += 1;
        self.content = None;
        self.stage.set_content((1.0, 1.0), None);
        self.title.set_label(if title.is_empty() { "Picture" } else { title });
        self.percent.set_label("");
        self.pages.set_visible_child_name("loading");
        if !root.is_visible() {
            self.before = gtk::prelude::GtkWindowExt::focus(&self.cx.window);
            root.set_visible(true);
            self.cx.dialogs.set_covered(true);
        }
        root.child_focus(gtk::DirectionType::TabForward);
        self.number
    }

    fn close(&mut self, root: &gtk::Overlay) {
        self.number += 1;
        self.content = None;
        self.stage.set_content((1.0, 1.0), None);
        root.set_visible(false);
        self.cx.dialogs.set_covered(false);
        if let Some(before) = self.before.take().filter(|w| w.is_mapped()) {
            gtk::prelude::GtkWindowExt::set_focus(&self.cx.window, Some(&before));
        }
    }

    fn fit(&mut self, sender: &ComponentSender<Self>) {
        let room = self.stage.room();
        // Not laid out yet: the stage tells when it is.
        if let Some(content) = self.content.as_ref().filter(|_| room.0 > 0.0) {
            self.show(fit(content.size(), room), sender);
        }
    }

    fn show(&mut self, view: View, sender: &ComponentSender<Self>) {
        let Some(content) = &self.content else { return };
        self.stage.set_view(view);
        self.percent.set_label(&percent(view.scale));
        if matches!(content, Content::Drawing(_)) && !std::mem::replace(&mut self.redraw_waits, true) {
            let input = sender.input_sender().clone();
            // The first drawing is waited for, the others come over an old one.
            let rest = if self.stage.is_empty() { Duration::ZERO } else { REST };
            glib::timeout_add_local_once(rest, move || input.emit(Msg::Redraw));
        }
    }

    fn redraw(&mut self, sender: &ComponentSender<Self>) {
        let Some(Content::Drawing(drawing)) = &self.content else { return };
        if self.drawing || self.redraw_waits {
            return;
        }
        let density = self.stage.scale_factor().max(1) as f64;
        let Some(area) = self.stage.missing_area(density) else { return };
        self.drawing = true;
        let (drawing, number, input) = (drawing.clone(), self.number, sender.input_sender().clone());
        relm4::spawn_blocking(move || {
            let pixels = |v: f64| (v * area.scale).ceil().max(1.0) as u32;
            let from = (area.x * area.scale, area.y * area.scale);
            let drawn = drawing.draw_part(area.scale, from, pixels(area.w), pixels(area.h));
            let layer = drawn.inspect_err(|e| eprintln!("Error: draw a part of a diagram: {e}")).ok();
            input.emit(Msg::Drawn(number, layer.map(|texture| area.layer(texture))));
        });
    }
}

async fn load(source: ImageSource) -> Result<Content, String> {
    if let ImageSource::File(path) = &source {
        let path = path.clone();
        let drawing = relm4::spawn_blocking(move || Drawing::read(&path)).await.map_err(|e| e.to_string())??;
        if let Some(drawing) = drawing {
            return Ok(Content::Drawing(drawing));
        }
    }
    let picture = load_picture(source, MAX_SIDE).await?;
    Ok(Content::Picture(picture.texture, (picture.width as f64, picture.height as f64)))
}

fn read_drawing(
    number: u64,
    input: &relm4::Sender<Msg>,
    svg: impl FnOnce() -> Result<String, String> + Send + 'static,
) {
    let input = input.clone();
    relm4::spawn_blocking(move || {
        let drawing = svg().and_then(|svg| Drawing::parse(svg.as_bytes()));
        input.emit(Msg::Loaded(number, drawing.map(Content::Drawing)));
    });
}

fn connect_keys(root: &gtk::Overlay, stage: &Stage, input: &relm4::Sender<Msg>) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (input, stage) = (input.clone(), stage.downgrade());
    keys.connect_key_pressed(move |keys, key, _, state| {
        // Nothing behind may react to a key.
        if state
            .intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK)
        {
            return glib::Propagation::Stop;
        }
        match key {
            gdk::Key::Escape => input.emit(Msg::Close),
            gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => input.emit(Msg::By(STEP, None)),
            gdk::Key::minus | gdk::Key::underscore | gdk::Key::KP_Subtract => input.emit(Msg::By(1.0 / STEP, None)),
            gdk::Key::_0 | gdk::Key::KP_0 => input.emit(Msg::Fit),
            gdk::Key::_1 | gdk::Key::KP_1 => input.emit(Msg::ActualSize),
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab => {
                let back = key == gdk::Key::ISO_Left_Tab;
                let way = if back { gtk::DirectionType::TabBackward } else { gtk::DirectionType::TabForward };
                let Some(root) = keys.widget() else { return glib::Propagation::Stop };
                // Round and round, never to the page behind.
                if !root.child_focus(way)
                    && let Some(stage) = stage.upgrade()
                {
                    stage.grab_focus();
                }
            }
            // For the button that has the focus.
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => return glib::Propagation::Proceed,
            _ => {}
        }
        glib::Propagation::Stop
    });
    root.add_controller(keys);
}

/// Drag moves, the wheel and two fingers zoom, a double click goes in or out,
/// a click beside the content closes.
fn connect_pointer(stage: &Stage, input: &relm4::Sender<Msg>) {
    let pointer = Rc::new(Cell::new((0.0, 0.0)));
    let motion = gtk::EventControllerMotion::new();
    let at = pointer.clone();
    motion.connect_motion(move |_, x, y| at.set((x, y)));
    let at = pointer.clone();
    motion.connect_enter(move |_, x, y| at.set((x, y)));
    stage.add_controller(motion);

    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    let (send, at) = (input.clone(), pointer);
    wheel.connect_scroll(move |wheel, _, by| {
        let pixels = if wheel.unit() == gdk::ScrollUnit::Wheel { by * NOTCH } else { by };
        send.emit(Msg::By(wheel_factor(pixels), Some(at.get())));
        glib::Propagation::Stop
    });
    stage.add_controller(wheel);

    let (moved, pinching) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
    let drag = gtk::GestureDrag::new();
    let last = Rc::new(Cell::new((0.0, 0.0)));
    let (m, l) = (moved.clone(), last.clone());
    drag.connect_drag_begin(move |_, _, _| {
        m.set(false);
        l.set((0.0, 0.0));
    });
    let (send, m, p) = (input.clone(), moved.clone(), pinching.clone());
    let update = move |drag: &gtk::GestureDrag, x: f64, y: f64| {
        let (dx, dy) = (x - last.get().0, y - last.get().1);
        last.set((x, y));
        if x.abs() + y.abs() > 2.0 {
            m.set(true);
            drag.widget().inspect(|w| w.set_cursor_from_name(Some("grabbing")));
        }
        if !p.get() {
            send.emit(Msg::Move(dx, dy));
        }
    };
    drag.connect_drag_update(update.clone());
    drag.connect_drag_end(move |drag, x, y| {
        update(drag, x, y);
        drag.widget().inspect(|w| w.set_cursor_from_name(Some("grab")));
    });
    stage.add_controller(drag);

    let pinch = gtk::GestureZoom::new();
    let state = Rc::new(RefCell::new((1.0, (0.0, 0.0))));
    let (s, p, m) = (state.clone(), pinching.clone(), moved.clone());
    pinch.connect_begin(move |pinch, _| {
        p.set(true);
        m.set(true);
        s.replace((1.0, pinch.bounding_box_center().unwrap_or_default()));
    });
    let send = input.clone();
    pinch.connect_scale_changed(move |pinch, scale| {
        let (before, from) = state.replace_with(|s| (scale, pinch.bounding_box_center().unwrap_or(s.1)));
        let to = state.borrow().1;
        send.emit(Msg::Pinch(scale / before, from, to));
    });
    pinch.connect_end(move |_, _| pinching.set(false));
    stage.add_controller(pinch);

    let click = gtk::GestureClick::new();
    let send = input.clone();
    click.connect_released(move |click, presses, x, y| {
        let Some(stage) = click.widget().and_downcast::<Stage>().filter(|_| !moved.get()) else { return };
        if !stage.is_on_content((x, y)) {
            send.emit(Msg::Close);
        } else if presses == 2 {
            send.emit(Msg::Toggle((x, y)));
        }
    });
    stage.add_controller(click);
}
