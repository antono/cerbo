//! The PDF viewer: all pages in a column, those near the view drawn.

mod layout;
mod worker;

use crate::viewer::{File, Frame};
use adw::prelude::*;
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AreaCx, MainView, icons};
use gtk::{gdk, glib};
use layout::{GAP, can_step, count, fit_scale, pages_between, step_zoom};
use relm4::{Component, ComponentParts, ComponentSender};
use std::sync::mpsc::Sender;
use worker::{Answer, Job};

/// Pages this near to the view are drawn before they are in it.
const NEAR: f64 = 600.0;

struct Page {
    widget: gtk::Picture,
    /// In points.
    size: (f64, f64),
    /// The scale of its texture; 0 without one.
    drawn: f64,
}

pub struct PdfViewer {
    frame: Frame,
    scroller: gtk::ScrolledWindow,
    column: gtk::Box,
    count: gtk::Label,
    percent: gtk::Button,
    smaller: gtk::Button,
    larger: gtk::Button,
    jobs: Sender<Job>,
    pages: Vec<Page>,
    zoom: f64,
    /// Logical pixels to a point.
    scale: f64,
    file: Option<File>,
    /// Which opening an answer belongs to.
    number: u64,
    look_waits: bool,
}

#[derive(Debug)]
pub enum Msg {
    File(Option<File>),
    Answer(Answer),
    Step(i32),
    FitWidth,
    /// The view moved or has another size.
    Moved,
    Look,
}

impl Component for PdfViewer {
    type Init = AreaCx;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = adw::Bin;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::Bin::builder().name("area-preview-pdf").hexpand(true).vexpand(true).build()
    }

    fn init(cx: AreaCx, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let pages = gtk::Label::builder().name("pdf-page-count").build();
        let smaller = icon_button("pdf-zoom-out", icons::ZOOM_OUT, "Zoom Out");
        let percent = gtk::Button::builder().name("pdf-zoom").css_classes(["flat", "numeric"]).build();
        percent.set_tooltip_text(Some("Fit Width"));
        let larger = icon_button("pdf-zoom-in", icons::ZOOM_IN, "Zoom In");
        for (button, msg) in
            [(&smaller, (|| Msg::Step(-1)) as fn() -> Msg), (&percent, || Msg::FitWidth), (&larger, || Msg::Step(1))]
        {
            let input = sender.input_sender().clone();
            button.connect_clicked(move |_| input.emit(msg()));
        }
        let column = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(GAP as i32).build();
        column.set_margin_top(GAP as i32);
        column.set_margin_bottom(GAP as i32);
        let scroller = gtk::ScrolledWindow::builder().child(&column).focusable(true).build();
        let v = scroller.vadjustment();
        let input = sender.input_sender().clone();
        v.connect_value_changed(move |_| input.emit(Msg::Moved));
        for side in [v, scroller.hadjustment()] {
            let input = sender.input_sender().clone();
            side.connect_page_size_notify(move |_| input.emit(Msg::Moved));
        }

        let extra: [gtk::Widget; 3] = [smaller.clone().upcast(), percent.clone().upcast(), larger.clone().upcast()];
        let input = sender.input_sender().clone();
        let on_file = move |file| input.emit(Msg::File(file));
        let frame = Frame::new(&cx, MainView::Pdf, "pdf-viewer", icons::PDF, &pages, &extra, &scroller, on_file);
        root.set_child(Some(frame.widget()));
        let input = sender.input_sender().clone();
        let jobs = worker::start(move |answer| input.emit(Msg::Answer(answer)));
        let mut model = PdfViewer {
            frame,
            scroller,
            column,
            count: pages,
            percent,
            smaller,
            larger,
            jobs,
            pages: Vec::new(),
            zoom: 1.0,
            scale: 1.0,
            file: None,
            number: 0,
            look_waits: false,
        };
        model.set_zoom(1.0);
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, _: &Self::Root) {
        match msg {
            Msg::File(file) => {
                let same = self.file.as_ref().map(|f| &f.uuid) == file.as_ref().map(|f| &f.uuid);
                self.number += 1;
                if !same || file.is_none() {
                    self.clear();
                    self.set_zoom(1.0);
                    self.scroller.vadjustment().set_value(0.0);
                }
                self.tell(match &file {
                    Some(file) => Job::Open(self.number, file.path.clone()),
                    None => Job::Close,
                });
                self.file = file;
            }
            Msg::Answer(Answer::Opened(number, _) | Answer::Page { number, .. }) if number != self.number => {}
            Msg::Answer(Answer::Opened(_, Ok(sizes))) => {
                self.fill(sizes);
                self.frame.show_content();
                self.resize();
                self.look_soon(&sender);
            }
            Msg::Answer(Answer::Opened(_, Err(e))) => self.frame.show_problem(&format!("This PDF cannot be shown: {e}")),
            Msg::Answer(Answer::Page { index, scale, texture, .. }) => {
                if let Some(page) = self.pages.get_mut(index) {
                    page.drawn = scale;
                    page.widget.set_paintable(Some(&texture));
                }
            }
            Msg::Step(way) => self.zoom_to(step_zoom(self.zoom, way), &sender),
            Msg::FitWidth => self.zoom_to(1.0, &sender),
            Msg::Moved => {
                self.resize();
                self.look_soon(&sender);
            }
            Msg::Look => {
                self.look_waits = false;
                self.look();
            }
        }
    }
}

impl PdfViewer {
    fn tell(&self, job: Job) {
        // It fails only when the thread could not start, which was reported.
        let _ = self.jobs.send(job);
    }

    fn clear(&mut self) {
        for page in self.pages.drain(..) {
            self.column.remove(&page.widget);
        }
        self.count.set_label("");
    }

    fn fill(&mut self, sizes: Vec<(f64, f64)>) {
        self.clear();
        self.count.set_label(&count(sizes.len()));
        for (index, size) in sizes.into_iter().enumerate() {
            let widget = gtk::Picture::builder().name("pdf-page").css_classes(["pdf-page"]).build();
            widget.set_alternative_text(Some(&format!("Page {}", index + 1)));
            widget.set_halign(gtk::Align::Center);
            widget.set_content_fit(gtk::ContentFit::Fill);
            self.column.append(&widget);
            self.pages.push(Page { widget, size, drawn: 0.0 });
        }
        self.scale = 0.0;
    }

    fn set_zoom(&mut self, zoom: f64) {
        self.zoom = zoom;
        self.percent.set_label(&format!("{}%", zoom * 100.0));
        self.smaller.set_sensitive(can_step(zoom, -1));
        self.larger.set_sensitive(can_step(zoom, 1));
    }

    fn zoom_to(&mut self, zoom: f64, sender: &ComponentSender<Self>) {
        self.set_zoom(zoom);
        self.resize();
        self.look_soon(sender);
    }

    /// Give every page its size at this zoom and width; the same place of the
    /// document stays at the top.
    fn resize(&mut self) {
        let Some(first) = self.pages.first() else { return };
        let room = self.scroller.width() as f64;
        let scale = fit_scale(room, first.size.0, self.zoom);
        if room <= 0.0 || (scale - self.scale).abs() < 1e-4 {
            return;
        }
        let v = self.scroller.vadjustment();
        let place = if v.upper() > 0.0 { v.value() / v.upper() } else { 0.0 };
        self.scale = scale;
        for page in &self.pages {
            let (w, h) = page_size(page.size, scale);
            page.widget.set_size_request(w as i32, h as i32);
        }
        if place > 0.0 {
            let scroller = self.scroller.clone();
            self.scroller.add_tick_callback(move |_, _| {
                let v = scroller.vadjustment();
                v.set_value(place * v.upper());
                glib::ControlFlow::Break
            });
        }
    }

    fn look_soon(&mut self, sender: &ComponentSender<Self>) {
        if !std::mem::replace(&mut self.look_waits, true) {
            let input = sender.input_sender().clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(30), move || input.emit(Msg::Look));
        }
    }

    /// Ask for the pages near the view, and let go of those far away.
    fn look(&mut self) {
        let v = self.scroller.vadjustment();
        let (top, bottom) = (v.value(), v.value() + v.page_size());
        let heights = || self.pages.iter().map(|p| page_size(p.size, self.scale).1);
        let near = pages_between(heights(), top - NEAR, bottom + NEAR);
        let seen = pages_between(heights(), top, bottom);
        let sharp = self.scale * self.scroller.scale_factor().max(1) as f64;
        let mut wanted: Vec<usize> = near.iter().copied().filter(|i| self.pages[*i].drawn != sharp).collect();
        wanted.sort_by_key(|i| !seen.contains(i));
        for (index, page) in self.pages.iter_mut().enumerate() {
            if page.drawn != 0.0 && !near.contains(&index) {
                page.drawn = 0.0;
                page.widget.set_paintable(gdk::Paintable::NONE);
            }
        }
        self.tell(Job::Draw { scale: sharp, pages: wanted });
    }
}

fn page_size((w, h): (f64, f64), scale: f64) -> (f64, f64) {
    ((w * scale).round().max(1.0), (h * scale).round().max(1.0))
}
