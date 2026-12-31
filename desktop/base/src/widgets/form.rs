//! A dialog with fields and one button that does something.

use super::focus_of;
use crate::AreaCx;
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::pin::Pin;
use std::rc::Rc;

/// What a field or a form thinks of its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    Fine,
    /// Something is still missing. The button waits; nobody is told off.
    Missing,
    /// It cannot be used, and why, as a sentence.
    Wrong(String),
}

impl Check {
    /// [`Check::Missing`] for blank text, else fine.
    pub fn filled(text: &str) -> Self {
        if text.trim().is_empty() { Check::Missing } else { Check::Fine }
    }

    pub fn from_problem(problem: Option<String>) -> Self {
        problem.map_or(Check::Fine, Check::Wrong)
    }
}

type Work = Pin<Box<dyn Future<Output = Result<(), String>>>>;

/// An `AdwDialog` with Cancel, a button named by a verb, and rows in between:
///
/// - the button waits until every check is [`Check::Fine`];
/// - what is wrong stands below the rows, and its row is marked;
/// - while the work runs, the rows are off, a spinner turns and the dialog does
///   not close; afterwards it closes, or stays with the error;
/// - Enter in an entry row presses the button, Esc is Cancel.
///
/// Its widgets are named `<name>-cancel`, `<name>-submit`, `<name>-message`,
/// `<name>-spinner` and `<name>-progress`.
///
/// ```ignore
/// let form = Form::new("rename", "Rename Note", "_Rename");
/// let title = adw::EntryRow::builder().name("rename-title").title("Title").build();
/// form.entry(&title, |text| Check::filled(text));
/// form.on_submit(move || {
///     let (cx, title) = (cx.clone(), title.text().to_string());
///     async move { cx.wait(move |s| s.page_rename(&vault, &uuid, &title)).await.map(drop).map_err(|e| e.to_string()) }
/// });
/// form.present(&cx);
/// ```
#[derive(Clone)]
pub struct Form(Rc<Inner>);

struct Inner {
    name: String,
    dialog: adw::Dialog,
    page: adw::PreferencesPage,
    rows: adw::PreferencesGroup,
    cancel: gtk::Button,
    submit: gtk::Button,
    spinner: adw::Spinner,
    message: gtk::Label,
    progress: gtk::ProgressBar,
    checks: RefCell<Vec<Box<dyn Fn() -> Check>>>,
    work: RefCell<Option<Rc<dyn Fn() -> Work>>>,
    stop: RefCell<Option<Rc<dyn Fn()>>>,
    busy: Cell<bool>,
    /// [`Inner::fit`] chose the height.
    fitted: Cell<bool>,
}

impl Form {
    /// `title` in Header Capitalization; `verb` for the button, with `_` before
    /// its access key: "_Create".
    pub fn new(name: &str, title: &str, verb: &str) -> Self {
        let cancel = gtk::Button::builder().name(format!("{name}-cancel")).label("_Cancel").use_underline(true).build();
        let submit = gtk::Button::builder().name(format!("{name}-submit")).label(verb).use_underline(true).build();
        submit.add_css_class("suggested-action");
        let spinner = adw::Spinner::builder().name(format!("{name}-spinner")).visible(false).build();
        let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
        header.pack_start(&cancel);
        header.pack_end(&submit);
        header.pack_end(&spinner);

        let message = gtk::Label::builder()
            .name(format!("{name}-message"))
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .xalign(0.0)
            .selectable(true)
            .visible(false)
            .accessible_role(gtk::AccessibleRole::Alert)
            .build();
        let progress =
            gtk::ProgressBar::builder().name(format!("{name}-progress")).show_text(true).visible(false).build();
        let rows = adw::PreferencesGroup::new();
        let foot = adw::PreferencesGroup::new();
        let notes = gtk::Box::new(gtk::Orientation::Vertical, 12);
        notes.append(&message);
        notes.append(&progress);
        foot.add(&notes);
        let page = adw::PreferencesPage::new();
        page.add(&rows);

        // The foot is outside the page: `add_group` puts groups after `rows`.
        let clamp = adw::Clamp::builder().maximum_size(600).child(&foot).build();
        clamp.set_margin_start(12);
        clamp.set_margin_end(12);
        clamp.set_margin_bottom(18);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.set_vexpand(true);
        content.append(&page);
        content.append(&clamp);
        clamp.set_visible(false);
        for part in [message.upcast_ref::<gtk::Widget>(), progress.upcast_ref()] {
            let (clamp, message, progress) = (clamp.downgrade(), message.downgrade(), progress.downgrade());
            part.connect_visible_notify(move |_| {
                let shown = message.upgrade().is_some_and(|m| m.get_visible())
                    || progress.upgrade().is_some_and(|p| p.get_visible());
                if let Some(clamp) = clamp.upgrade() {
                    clamp.set_visible(shown);
                }
            });
        }
        let view = adw::ToolbarView::builder().content(&content).build();
        view.add_top_bar(&header);
        // GTK tells no widget its width but a drawing area.
        let ruler = gtk::DrawingArea::builder().valign(gtk::Align::Start).height_request(1).can_target(false).build();
        let whole = gtk::Overlay::builder().child(&view).build();
        whole.add_overlay(&ruler);
        let dialog = adw::Dialog::builder().title(title).content_width(460).child(&whole).build();
        dialog.set_default_widget(Some(&submit));

        let me = Self(Rc::new(Inner {
            name: name.into(),
            dialog,
            page,
            rows,
            cancel,
            submit,
            spinner,
            message,
            progress,
            checks: RefCell::default(),
            work: RefCell::default(),
            stop: RefCell::default(),
            busy: Cell::new(false),
            fitted: Cell::new(false),
        }));
        let (weak, width) = (Rc::downgrade(&me.0), Cell::new(0));
        ruler.connect_resize(move |_, now, _| {
            if width.replace(now) == now {
                return;
            }
            // Not in the middle of a layout, and until the dialog has moved
            // to the edge of a narrow window, or back.
            let Some(dialog) = weak.upgrade().map(|me| me.dialog.clone()) else { return };
            let (weak, left) = (weak.clone(), Cell::new(30));
            dialog.add_tick_callback(move |_, _| {
                left.set(left.get() - 1);
                match weak.upgrade().filter(|_| left.get() > 0) {
                    Some(me) => me.fit_width(),
                    None => return glib::ControlFlow::Break,
                }
                glib::ControlFlow::Continue
            });
        });
        let weak = Rc::downgrade(&me.0);
        me.0.cancel.connect_clicked(move |_| {
            if let Some(me) = weak.upgrade() {
                me.leave();
            }
        });
        let weak = Rc::downgrade(&me.0);
        me.0.dialog.connect_close_attempt(move |_| {
            if let Some(me) = weak.upgrade() {
                me.leave();
            }
        });
        let weak = Rc::downgrade(&me.0);
        me.0.submit.connect_clicked(move |_| {
            if let Some(me) = weak.upgrade() {
                me.run();
            }
        });
        me
    }

    pub fn dialog(&self) -> &adw::Dialog {
        &self.0.dialog
    }

    /// A sentence above the rows.
    pub fn describe(&self, text: &str) {
        self.0.rows.set_description(Some(text));
    }

    /// Add a row to the first group.
    pub fn row(&self, row: &impl IsA<gtk::Widget>) {
        self.0.rows.add(row);
    }

    /// Add a whole group after the first one.
    pub fn group(&self, group: &adw::PreferencesGroup) {
        self.0.page.add(group);
    }

    /// Add an entry row (also a password row) and check its text on every
    /// change. A row whose text is wrong is marked.
    pub fn entry(&self, row: &impl IsA<adw::EntryRow>, check: impl Fn(&str) -> Check + 'static) {
        self.0.rows.add(row.upcast_ref::<adw::EntryRow>());
        self.watch(row, check);
    }

    /// [`Self::entry`] for a row in a group of your own.
    pub fn watch(&self, row: &impl IsA<adw::EntryRow>, check: impl Fn(&str) -> Check + 'static) {
        let row = row.upcast_ref::<adw::EntryRow>();
        row.set_activates_default(true);
        if self.0.dialog.focus().is_none() {
            self.0.dialog.set_focus(Some(row));
        }
        let weak = row.downgrade();
        self.0.checks.borrow_mut().push(Box::new(move || {
            let Some(row) = weak.upgrade() else { return Check::Fine };
            let result = check(&row.text());
            let wrong = matches!(result, Check::Wrong(_));
            if wrong {
                row.add_css_class("error");
            } else {
                row.remove_css_class("error");
            }
            focus_of(&row).update_state(&[gtk::accessible::State::Invalid(if wrong {
                gtk::AccessibleInvalidState::True
            } else {
                gtk::AccessibleInvalidState::False
            })]);
            result
        }));
        let form = Rc::downgrade(&self.0);
        row.connect_changed(move |_| {
            if let Some(form) = form.upgrade() {
                form.check();
            }
        });
        self.0.check();
    }

    /// A check over several fields. Call [`Self::refresh`] when a widget that is
    /// not an entry row changes.
    pub fn check(&self, check: impl Fn() -> Check + 'static) {
        self.0.checks.borrow_mut().push(Box::new(check));
        self.0.check();
    }

    pub fn refresh(&self) {
        self.0.check();
    }

    /// What the button does. `Err` is shown in the dialog, which stays open.
    pub fn on_submit<F>(&self, work: impl Fn() -> F + 'static)
    where
        F: Future<Output = Result<(), String>> + 'static,
    {
        self.0.work.replace(Some(Rc::new(move || Box::pin(work()))));
    }

    /// Let Cancel work while the work runs: `stop` asks it to end, and the
    /// future then answers as it does for any other end.
    pub fn on_stop(&self, stop: impl Fn() + 'static) {
        self.0.stop.replace(Some(Rc::new(stop)));
    }

    /// How far the running work is; without a fraction the bar only moves. It
    /// goes when the work ends.
    pub fn progress(&self, text: &str, fraction: Option<f64>) {
        let bar = &self.0.progress;
        if !self.0.busy.get() {
            return;
        }
        bar.set_text(Some(text));
        match fraction {
            Some(fraction) => bar.set_fraction(fraction.clamp(0.0, 1.0)),
            None => bar.pulse(),
        }
        if !bar.is_visible() {
            bar.set_visible(true);
            self.0.fit();
        }
    }

    pub fn is_busy(&self) -> bool {
        self.0.busy.get()
    }

    /// Show it as `<name>-dialog`, with the focus in the first entry row.
    pub fn present(&self, cx: &AreaCx) {
        cx.dialogs.present(&self.prepare(), &self.0.dialog);
    }

    /// [`Self::present`] for work that must be answered first: no hotkey of the
    /// app works over it.
    pub fn present_blocking(&self, cx: &AreaCx) {
        cx.dialogs.present_blocking(&self.prepare(), &self.0.dialog);
    }

    /// Ready to be shown; answers the dialog's name.
    fn prepare(&self) -> String {
        // The dialog owns the form from here to its end.
        let me = RefCell::new(Some(self.clone()));
        self.0.dialog.connect_closed(move |_| drop(me.take()));
        // A menu that opened it closes meanwhile and gives the focus away.
        if let Some(first) = self.0.dialog.focus() {
            let first = first.downgrade();
            self.0.dialog.connect_map(move |_| {
                let first = first.clone();
                glib::idle_add_local_once(move || {
                    let Some(first) = first.upgrade() else { return };
                    let focus = first.root().and_then(|r| r.focus());
                    if !focus.is_some_and(|f| f == first || f.is_ancestor(&first)) {
                        first.grab_focus();
                    }
                });
            });
        }
        format!("{}-dialog", self.0.name)
    }
}

impl Inner {
    fn check(&self) {
        if self.busy.get() {
            return;
        }
        // Every check runs, so that every wrong row is marked.
        let results: Vec<Check> = self.checks.borrow().iter().map(|check| check()).collect();
        self.submit.set_sensitive(results.iter().all(|r| *r == Check::Fine));
        let wrong = results.into_iter().find_map(|r| if let Check::Wrong(text) = r { Some(text) } else { None });
        self.say(wrong.as_deref());
    }

    fn say(&self, problem: Option<&str>) {
        self.message.set_label(problem.unwrap_or(""));
        self.message.set_visible(problem.is_some());
        if problem.is_some() {
            self.message.add_css_class("error");
        } else {
            self.message.remove_css_class("error");
        }
        self.fit();
    }

    /// Make room for the foot: a dialog keeps the height it was opened with.
    /// It does not shrink again, so that it is quiet while the person types.
    fn fit(&self) {
        let (dialog, content) = (&self.dialog, self.dialog.child());
        let Some(content) = content.filter(|c| c.is_mapped()) else { return };
        let (_, needed, _, _) = content.measure(gtk::Orientation::Vertical, content.width());
        if needed > content.height().max(dialog.content_height()) {
            dialog.set_content_height(needed);
            self.fitted.set(true);
        }
    }

    /// The window became narrower or wider, and the texts wrap differently.
    fn fit_width(&self) {
        let Some(content) = self.dialog.child().filter(|c| c.is_mapped()) else { return };
        let (_, needed, _, _) = content.measure(gtk::Orientation::Vertical, content.width());
        if self.fitted.get() && needed < self.dialog.content_height() {
            self.dialog.set_content_height(needed);
        } else {
            self.fit();
        }
    }

    fn set_busy(&self, busy: bool) {
        self.busy.set(busy);
        self.page.set_sensitive(!busy);
        self.spinner.set_visible(busy);
        self.submit.set_sensitive(!busy);
        self.cancel.set_sensitive(!busy || self.stop.borrow().is_some());
        self.dialog.set_can_close(!busy);
        if !busy {
            self.progress.set_visible(false);
        }
    }

    fn leave(&self) {
        if !self.busy.get() {
            self.dialog.close();
        } else if let Some(stop) = self.stop.borrow().clone() {
            self.cancel.set_sensitive(false);
            stop();
        }
    }

    fn run(self: &Rc<Self>) {
        let work = self.work.borrow().clone();
        let Some(work) = work.filter(|_| !self.busy.get()) else { return };
        let focus = self.dialog.root().and_then(|r| r.focus()).map(|f| f.downgrade());
        self.say(None);
        self.set_busy(true);
        let me = self.clone();
        glib::spawn_future_local(async move {
            let result = work().await;
            me.set_busy(false);
            match result {
                Ok(()) => drop(me.dialog.close()),
                Err(problem) => {
                    me.say(Some(&problem));
                    // Turning the rows off took it away.
                    if let Some(focus) = focus.and_then(|f| f.upgrade()) {
                        focus.grab_focus();
                    }
                }
            }
        });
    }
}
