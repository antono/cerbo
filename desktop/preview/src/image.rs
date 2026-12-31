//! The picture viewer.

use crate::paint::Sheet;
use crate::viewer::{File, Frame};
use adw::prelude::*;
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AppMsg, AreaCx, MainView, icons};
use cerbo_ui_markdown::{Animation, ImageSource, Picture, load_picture};
use relm4::{Component, ComponentParts, ComponentSender};

/// Pixels on a side of the texture; the zoom viewer draws as many.
pub const MAX_SIDE: u32 = 8192;

pub struct ImageViewer {
    cx: AreaCx,
    frame: Frame,
    sheet: Sheet,
    scroller: gtk::ScrolledWindow,
    size: gtk::Label,
    fit_button: gtk::Button,
    fit: bool,
    file: Option<File>,
}

#[derive(Debug)]
pub enum Msg {
    File(Option<File>),
    Loaded(File, Result<Picture, String>),
    ToggleFit,
    Enlarge,
}

impl Component for ImageViewer {
    type Init = AreaCx;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = adw::Bin;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::Bin::builder().name("area-preview-image").hexpand(true).vexpand(true).build()
    }

    fn init(cx: AreaCx, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let size = gtk::Label::builder().name("image-size").build();
        let fit_button = gtk::Button::builder().name("image-fit").css_classes(["flat"]).build();
        let fullscreen = icon_button("image-fullscreen", icons::FULLSCREEN, "Fullscreen");
        let sheet = Sheet::new("image-viewer-img");
        sheet.set_cursor_from_name(Some("zoom-in"));
        let scroller = gtk::ScrolledWindow::builder().child(&sheet).vexpand(true).focusable(true).build();
        sheet.set_margin_top(12);
        sheet.set_margin_bottom(12);
        sheet.set_margin_start(12);
        sheet.set_margin_end(12);

        let input = sender.input_sender().clone();
        fit_button.connect_clicked(move |_| input.emit(Msg::ToggleFit));
        let input = sender.input_sender().clone();
        fullscreen.connect_clicked(move |_| input.emit(Msg::Enlarge));
        let click = gtk::GestureClick::new();
        let input = sender.input_sender().clone();
        click.connect_released(move |click, _, x, y| {
            let sheet = click.widget().and_downcast::<Sheet>();
            if sheet.is_some_and(|s| s.is_on_picture((x, y))) {
                input.emit(Msg::Enlarge);
            }
        });
        sheet.add_controller(click);

        let extra: [gtk::Widget; 2] = [fit_button.clone().upcast(), fullscreen.upcast()];
        let input = sender.input_sender().clone();
        let on_file = move |file| input.emit(Msg::File(file));
        let frame = Frame::new(&cx, MainView::Image, "image-viewer", icons::PICTURE, &size, &extra, &scroller, on_file);
        root.set_child(Some(frame.widget()));
        let model = ImageViewer { cx, frame, sheet, scroller, size, fit_button, fit: true, file: None };
        model.show_fit();
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, _: &Self::Root) {
        match msg {
            Msg::File(file) => {
                let same = file.is_some() && self.file.as_ref().map(|f| &f.uuid) == file.as_ref().map(|f| &f.uuid);
                self.file = file.clone();
                if !same {
                    self.sheet.set_picture(None, (1.0, 1.0));
                    self.size.set_label("");
                    self.fit = true;
                    self.show_fit();
                }
                let Some(file) = file else { return };
                let input = sender.input_sender().clone();
                relm4::spawn_local(async move {
                    let picture = load_picture(ImageSource::File(file.path.clone()), MAX_SIDE).await;
                    input.emit(Msg::Loaded(file, picture));
                });
            }
            Msg::Loaded(file, picture) => {
                if self.file.as_ref() != Some(&file) {
                    return;
                }
                match picture {
                    Ok(p) => {
                        self.size.set_label(&format!("{} × {}", p.width, p.height));
                        self.sheet.set_picture(Some(&p.texture), (p.width as f64, p.height as f64));
                        self.frame.show_content();
                        self.animate(file);
                    }
                    Err(e) => {
                        eprintln!("Error: {}: {e}", file.path.display());
                        self.frame.show_problem("This image cannot be shown.");
                    }
                }
            }
            Msg::ToggleFit => {
                self.fit = !self.fit;
                self.show_fit();
            }
            Msg::Enlarge => {
                if let Some(file) = &self.file {
                    let title = self.cx.state.read().title(&file.uuid).unwrap_or_default().to_owned();
                    self.cx.send(AppMsg::ZoomPicture { file: file.path.clone(), title });
                }
            }
        }
    }
}

impl ImageViewer {
    /// The button says what a press shows.
    fn show_fit(&self) {
        let (label, tip) = if self.fit { ("100%", "Actual Size") } else { ("Fit", "Fit to the Window") };
        self.fit_button.set_label(label);
        self.fit_button.set_tooltip_text(Some(tip));
        let policy = if self.fit { gtk::PolicyType::Never } else { gtk::PolicyType::Automatic };
        self.scroller.set_policy(policy, policy);
        self.sheet.set_fit(self.fit);
    }

    fn animate(&self, file: File) {
        let (sheet, number) = (self.sheet.downgrade(), self.sheet.number());
        relm4::spawn_local(async move {
            let Some(animation) = Animation::load(file.path, MAX_SIDE).await else { return };
            let Some(widget) = sheet.upgrade().filter(|s| s.number() == number) else { return };
            animation.play(&widget, move |texture| {
                // Until another picture takes its place.
                let shown = sheet.upgrade().filter(|s| s.number() == number);
                shown.inspect(|s| s.set_texture(texture)).is_some()
            });
        });
    }
}
