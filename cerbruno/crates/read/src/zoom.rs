//! A picture or a diagram over the whole window, to zoom and move.

use std::cell::Cell;
use std::path::PathBuf;

use cerbruno_shell::{Colors, Event, Picture, Shell, icons, widgets};
use rune::{
    Cursor, Cx, Drag, El, Image, Key, KeyEvent, MagnifyEvent, Phase, Tx, WheelEvent, el, row, text,
};
use rune_kit::{Button, ButtonVariant, IconButton, IconButtonVariant, Kit, KitCx, mermaid};

use crate::known;
use crate::look::{PAGE, look};

const MIN: f32 = 0.1;
const MAX: f32 = 10.0;
const STEP: f32 = 1.25;
/// Kept free around the fitted content.
const MARGIN: f32 = 16.0;
/// A press that moved further is no click.
const STILL: f32 = 2.0;
/// The same for a finger, which is never as still.
const STILL_FINGER: f32 = 8.0;

/// Where the content stands in the window: its top left corner and its scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub scale: f32,
    pub x: f32,
    pub y: f32,
}

/// All of the content in the middle, never larger than it is.
pub fn fitted(content: [f32; 2], stage: [f32; 2]) -> Place {
    let room = |i: usize| (stage[i] - 2.0 * MARGIN).max(1.0) / content[i].max(1.0);
    centred(content, stage, room(0).min(room(1)).min(1.0))
}

fn centred(content: [f32; 2], stage: [f32; 2], scale: f32) -> Place {
    let start = |i: usize| (stage[i] - content[i] * scale) / 2.0;
    Place {
        scale,
        x: start(0),
        y: start(1),
    }
}

impl Place {
    /// `factor` times larger, while what is at `at` stays there.
    fn zoomed(self, factor: f32, at: [f32; 2]) -> Place {
        let scale = (self.scale * factor).clamp(MIN, MAX);
        let k = scale / self.scale;
        Place {
            scale,
            x: at[0] - (at[0] - self.x) * k,
            y: at[1] - (at[1] - self.y) * k,
        }
    }

    fn holds(&self, content: [f32; 2], at: [f32; 2]) -> bool {
        let inside =
            |start: f32, i: usize| (start..start + content[i] * self.scale).contains(&at[i]);
        inside(self.x, 0) && inside(self.y, 1)
    }
}

enum Subject {
    Image(Image),
    Diagram(String),
}

struct Open {
    subject: Subject,
    name: String,
    /// Where the person put it, in a window of this size. `None` is fitted,
    /// and so is every other size.
    place: Option<(Place, [f32; 2])>,
    /// What was drawn last: the handlers count from there.
    shown: Cell<Shown>,
    /// The place before the drag that is going on.
    drag: Option<Place>,
}

/// The sizes of the content and of the window.
#[derive(Clone, Copy, Default)]
struct Shown {
    content: [f32; 2],
    stage: [f32; 2],
}

impl Open {
    fn now(&self) -> Place {
        let Shown { content, stage } = self.shown.get();
        match self.place {
            Some((place, size)) if size == stage => place,
            _ => fitted(content, stage),
        }
    }

    fn put(&mut self, place: Place) {
        self.place = Some((place, self.shown.get().stage));
    }
}

#[derive(Default)]
pub struct Zoom(Option<Open>);

/// Show a picture of a page. `file` gives a drawing (SVG) its full sharpness.
pub fn open_image(s: &mut Shell, image: Image, file: Option<PathBuf>, name: &str, tx: &mut Tx) {
    let image = match file {
        Some(file) if is_drawing(&file) => known::read_drawing(s, &file, SHARP),
        _ => image,
    };
    open(s, Subject::Image(image), name, tx);
}

pub fn open_diagram(s: &mut Shell, source: String, tx: &mut Tx) {
    open(s, Subject::Diagram(source), "Diagram", tx);
}

/// The longer side a drawing is made of when it can be enlarged.
const SHARP: f32 = 4096.0;

fn is_drawing(file: &std::path::Path) -> bool {
    file.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

fn open(s: &mut Shell, subject: Subject, name: &str, tx: &mut Tx) {
    s.close_dialogs(tx);
    s.blocking_modal(true);
    s.insert(Zoom(Some(Open {
        subject,
        name: name.to_owned(),
        place: None,
        shown: Cell::default(),
        drag: None,
    })));
}

fn close(s: &mut Shell) {
    if s.get_mut::<Zoom>().0.take().is_some() {
        s.blocking_modal(false);
    }
}

pub fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::ZoomPicture(Picture::File { path, title }) => {
            let image = known::read_drawing(s, path, SHARP);
            open(s, Subject::Image(image), title, tx);
        }
        Event::ZoomPicture(Picture::Diagram(source)) => open_diagram(s, source.clone(), tx),
        Event::CloseDialogs | Event::VaultClosing => close(s),
        _ => {}
    }
}

/// Do something with what is shown.
fn change(f: impl Fn(&mut Open) + Copy + 'static) -> impl Fn(&mut Shell, &mut Tx) + Copy {
    move |s, tx| {
        if let Some(open) = &mut s.get_mut::<Zoom>().0 {
            tx.instant();
            f(open);
        }
    }
}

/// Zoom at the middle of the window, as the buttons and the keys do.
fn step(open: &mut Open, factor: f32) {
    let [w, h] = open.shown.get().stage;
    open.put(open.now().zoomed(factor, [w / 2.0, h / 2.0]));
}

fn fit(open: &mut Open) {
    open.place = None;
}

fn full_size(open: &mut Open) {
    let Shown { content, stage } = open.shown.get();
    open.put(centred(content, stage, 1.0));
}

fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let is_space = ev.key == Key::Text(" ".into());
    // These belong to the button that has the focus.
    if matches!(ev.key, Key::Tab | Key::Enter) || is_space {
        return false;
    }
    let plain = !(ev.mods.cmd || ev.mods.alt);
    match &ev.key {
        Key::Escape => close(s),
        Key::Text(typed) if plain => match typed.as_str() {
            "+" | "=" => change(|open| step(open, STEP))(s, tx),
            "-" | "_" => change(|open| step(open, 1.0 / STEP))(s, tx),
            "0" => change(fit)(s, tx),
            "1" => change(full_size)(s, tx),
            _ => {}
        },
        _ => {}
    }
    true
}

fn on_wheel(s: &mut Shell, ev: WheelEvent, tx: &mut Tx) -> bool {
    if let Some(open) = &mut s.get_mut::<Zoom>().0 {
        tx.instant();
        let now = open.now();
        open.put(match ev.touch {
            // Two fingers that move together.
            true => Place {
                x: now.x + ev.dx,
                y: now.y + ev.dy,
                ..now
            },
            false => now.zoomed((ev.dy * 0.002).exp(), [ev.x, ev.y]),
        });
    }
    true
}

/// A pinch, or the wheel with Ctrl.
fn on_magnify(s: &mut Shell, ev: MagnifyEvent, tx: &mut Tx) -> bool {
    let factor = match ev.wheel && ev.ticks.is_none() {
        // Rune divides the pixels of a touchpad by 200. As fast as the wheel.
        true => (ev.delta * 200.0 * 0.002).exp(),
        false => (1.0 + ev.delta).max(0.1),
    };
    if let Some(open) = &mut s.get_mut::<Zoom>().0 {
        tx.instant();
        open.put(open.now().zoomed(factor, [ev.x, ev.y]));
    }
    true
}

fn on_drag(s: &mut Shell, drag: &mut Drag, tx: &mut Tx) {
    let Some(open) = &mut s.get_mut::<Zoom>().0 else {
        return;
    };
    tx.instant();
    let moved = [drag.x - drag.start_x, drag.y - drag.start_y];
    let limit = if drag.touch() { STILL_FINGER } else { STILL };
    let still = moved.iter().all(|d| d.abs() <= limit);
    match drag.phase {
        Phase::Down => open.drag = Some(open.now()),
        Phase::Move => {
            if let Some(from) = open.drag.filter(|_| !still) {
                open.put(Place {
                    x: from.x + moved[0],
                    y: from.y + moved[1],
                    ..from
                });
            }
        }
        // A second finger came down, for one: go on from where the picture is.
        Phase::Up if drag.cancelled() => open.drag = None,
        Phase::Up => {
            // It may have been moved and come back.
            let from = open.drag.take();
            let still = still && from == Some(open.now());
            let at = [drag.start_x, drag.start_y];
            let Shown { content, stage } = open.shown.get();
            let beside = !open.now().holds(content, at);
            if still && beside {
                close(s);
            } else if still && drag.clicks == 2 {
                let is_fitted = (open.now().scale - fitted(content, stage).scale).abs() < 0.01;
                match is_fitted {
                    true => open.put(open.now().zoomed(2.0, at)),
                    false => fit(open),
                }
            }
        }
    }
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(open) = &s.get::<Zoom>().0 else {
        return;
    };
    let k = cx.kit();
    let (w, h) = widgets::room(cx);
    let content = content(&open.subject, &k);
    let size = content.as_ref().map_or([0.0, 0.0], |(_, size)| *size);
    open.shown.set(Shown {
        content: size,
        stage: [w, h],
    });
    let place = open.now();
    let all = || Some(0.0);
    let stage = el()
        .key("read-zoom-stage")
        .pin(all(), all(), all(), all())
        .clip_soft(0.0)
        .cursor(match open.drag {
            Some(_) => Cursor::Grabbing,
            None => Cursor::Grab,
        })
        .on_wheel(on_wheel)
        .on_magnify(on_magnify)
        .on_drag(on_drag);
    let stage = match content {
        Ok((content, _)) => stage.child(
            el().key("read-zoom-content")
                .absolute(place.x, place.y)
                .size(size[0], size[1])
                .origin(0.0, 0.0)
                .scale(place.scale)
                .child(content),
        ),
        Err(why) => stage.child(
            row().w_full().h_full().center().child(
                text(why)
                    .role("alert")
                    .font(k.ty.body)
                    .color(k.c.text_muted),
            ),
        ),
    };
    layer.push(
        el().key("read-zoom")
            .role("dialog")
            .label(open.name.clone())
            .pin(all(), all(), all(), all())
            .fill(k.ext::<Colors>().editor.alpha(0.94))
            .modal(false, close)
            .focusable(true)
            .autofocus()
            .no_focus_ring()
            .on_key(on_key)
            .child(stage)
            .child(toolbar(place.scale, &k)),
    );
}

/// The picture at its own size.
fn content(subject: &Subject, k: &Kit) -> Result<(El, [f32; 2]), &'static str> {
    match subject {
        Subject::Image(image) if image.error().is_some() => Err("This picture cannot be shown."),
        Subject::Image(image) => {
            let size = image.intrinsic_size().unwrap_or([0.0, 0.0]);
            let picture = el().size(size[0], size[1]).pixels(image.pixels());
            Ok((picture, size))
        }
        Subject::Diagram(source) => {
            let style = look(k, PAGE).style;
            let drawing = mermaid::try_drawing(source, &style, f32::INFINITY)
                .map_err(|_| "This picture cannot be shown.")?;
            Ok((drawing.el, drawing.size))
        }
    }
}

fn toolbar(scale: f32, k: &Kit) -> El {
    let button = |mark, label: &str, help: &str| {
        IconButton::new(mark)
            .variant(IconButtonVariant::Ghost)
            .label(label)
            .help(help)
    };
    let zoom_out = button(&icons::MINUS, "Zoom out", "Zoom out (−)")
        .on_press(change(|open| step(open, 1.0 / STEP)));
    let zoom_in =
        button(&icons::PLUS, "Zoom in", "Zoom in (+)").on_press(change(|open| step(open, STEP)));
    let fit_all =
        button(&icons::MAXIMIZE, "Fit to screen", "Fit to screen (0)").on_press(change(fit));
    let full = Button::new("100%")
        .variant(ButtonVariant::Ghost)
        .help("Actual size (1)")
        .on_press(change(full_size));
    let leave = button(&icons::X, "Close", "Close (Esc)").on_press(close);
    let percent = text(format!("{}%", (scale * 100.0).round()))
        .key("read-zoom-percent")
        .font(k.ty.text_small)
        .color(k.c.text_base);
    let bar = row()
        .key("read-zoom-bar")
        .role("toolbar")
        .label("Zoom")
        .padding(4.0)
        .gap(4.0)
        .center_y()
        .radius(10.0)
        .fill(k.c.bg_base)
        .border(1.0, k.c.border_base)
        .child(zoom_out.build(k))
        .child(row().w(48.0).center().child(percent))
        .child(zoom_in.build(k))
        .child(fit_all.build(k))
        .child(full.build(k))
        .child(el().w(1.0).h(20.0).fill(k.c.border_base))
        .child(leave.build(k));
    row()
        .pin(Some(0.0), None, Some(0.0), Some(16.0))
        .center()
        .child(bar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_with_a_margin_but_never_larger_than_it_is() {
        let small = fitted([100.0, 50.0], [1000.0, 800.0]);
        assert_eq!(
            small,
            Place {
                scale: 1.0,
                x: 450.0,
                y: 375.0
            }
        );
        let wide = fitted([1936.0, 100.0], [1000.0, 800.0]);
        assert_eq!((wide.scale, wide.x), (0.5, 16.0));
    }

    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let place = fitted([400.0, 400.0], [1000.0, 800.0]);
        let zoomed = place.zoomed(STEP, [400.0, 300.0]);
        let point = |p: Place| ((400.0 - p.x) / p.scale, (300.0 - p.y) / p.scale);
        assert_eq!(point(place), point(zoomed));
        assert_eq!(place.zoomed(100.0, [0.0, 0.0]).scale, MAX);
        assert_eq!(place.zoomed(0.001, [0.0, 0.0]).scale, MIN);
    }
}
