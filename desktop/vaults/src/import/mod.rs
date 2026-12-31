//! Import Vault: which app the notes come from, their folder, where they go,
//! and what will be made, before anything is written.

mod logic;

use crate::forms;
use crate::names::{folder_of, new_vault_check, storage_hint, typed_path};
use crate::vaults::Vaults;
use adw::prelude::*;
use cerbo_core::vault::Vault;
use cerbo_core::vault_folder::free_folder;
use cerbo_core::vault_import::{Detection, Format, ImportReport};
use cerbo_services::local::ImportTarget;
use cerbo_services::{AppEvent, ServiceError};
use cerbo_ui::pick::{Pick, What};
use cerbo_ui::widgets::Check;
use cerbo_ui::{AreaCx, News, Question};
use gtk::glib;
use logic::{SOURCES, source_name};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

/// What core says of a folder whose notes were imported before.
const IMPORTED_BEFORE: &str = "was already imported";

const STEPS: [&str; 4] = ["Source", "Folder", "Target", "Preview"];

struct Import {
    vaults: Vaults,
    storage: Option<PathBuf>,
    dialog: adw::Dialog,
    title: adw::WindowTitle,
    pages: gtk::Stack,
    back: gtk::Button,
    next: gtk::Button,
    spinner: adw::Spinner,
    message: gtk::Label,
    progress: gtk::ProgressBar,

    folder_group: adw::PreferencesGroup,
    source_row: adw::ActionRow,
    detected_row: adw::ActionRow,
    switch: gtk::Button,

    as_new: gtk::CheckButton,
    name: adw::EntryRow,
    place: adw::EntryRow,
    place_group: adw::PreferencesGroup,
    new_group: adw::PreferencesGroup,
    existing: adw::ComboRow,
    preview: gtk::Box,

    /// The vaults `existing` offers, in its order.
    targets: Vec<Vault>,
    step: Cell<usize>,
    busy: Cell<bool>,
    format: Cell<Format>,
    source: RefCell<Option<PathBuf>>,
    detected: RefCell<Option<Detection>>,
    radios: RefCell<Vec<(Format, gtk::CheckButton)>>,
}

pub async fn ask(vaults: &Vaults) {
    let cx = vaults.cx();
    let storage = cx.wait(|s| s.storage_dir()).await.ok();
    Import::new(vaults, storage).present(cx);
}

fn page(name: &str) -> (gtk::ScrolledWindow, gtk::Box) {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 18);
    let clamp = adw::Clamp::builder().maximum_size(600).child(&content).build();
    clamp.set_margin_top(18);
    clamp.set_margin_bottom(18);
    clamp.set_margin_start(12);
    clamp.set_margin_end(12);
    let scroller = gtk::ScrolledWindow::builder()
        .name(name)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&clamp)
        .build();
    (scroller, content)
}

/// A row with a radio button; a click anywhere on it chooses it.
fn radio_row(name: &str, title: &str, subtitle: &str) -> (adw::ActionRow, gtk::CheckButton) {
    let radio = gtk::CheckButton::builder().name(name).valign(gtk::Align::Center).build();
    let row = adw::ActionRow::builder()
        .name(format!("{name}-row"))
        .title(title)
        .subtitle(subtitle)
        .activatable_widget(&radio)
        .build();
    row.add_prefix(&radio);
    (row, radio)
}

impl Import {
    fn new(vaults: &Vaults, storage: Option<PathBuf>) -> Rc<Self> {
        let cx = vaults.cx();
        let (targets, open) = {
            let state = cx.state.read();
            let there = |v: &&Vault| !state.missing_vaults.contains(&v.id);
            (state.vaults.iter().filter(there).cloned().collect::<Vec<_>>(), state.vault.clone())
        };

        let back = gtk::Button::builder().name("import-back").label("_Back").use_underline(true).build();
        let next = gtk::Button::builder().name("import-next").use_underline(true).build();
        next.add_css_class("suggested-action");
        let spinner = adw::Spinner::builder().name("import-spinner").visible(false).build();
        let title = adw::WindowTitle::new("Import Vault", "");
        title.set_widget_name("import-step");
        let header = adw::HeaderBar::builder()
            .title_widget(&title)
            .show_start_title_buttons(false)
            .show_end_title_buttons(false)
            .build();
        header.pack_start(&back);
        header.pack_end(&next);
        header.pack_end(&spinner);

        // 1. The app.
        let (source_page, content) = page("import-source");
        let group = adw::PreferencesGroup::builder()
            .title("Where Are Your Notes From?")
            .description("Your notes are only read. The source folder is never changed.")
            .build();
        let mut radios: Vec<(Format, gtk::CheckButton)> = Vec::new();
        for (format, label, hint) in SOURCES {
            let (row, radio) = radio_row(&format!("import-source-{}", format.as_str()), label, hint);
            radio.set_group(radios.first().map(|(_, first)| first));
            group.add(&row);
            radios.push((format, radio));
        }
        content.append(&group);

        // 2. Its folder.
        let (folder_page, content) = page("import-folder");
        let folder_group = adw::PreferencesGroup::new();
        let source_row = adw::ActionRow::builder().name("import-source-path").use_markup(false).build();
        source_row.set_title("No Folder Chosen");
        let choose = gtk::Button::builder().name("import-choose").label("Choose…").valign(gtk::Align::Center).build();
        source_row.add_suffix(&choose);
        source_row.set_activatable_widget(Some(&choose));
        let detected_row = adw::ActionRow::builder().name("import-detected").use_markup(false).visible(false).build();
        let switch = gtk::Button::builder().name("import-switch").valign(gtk::Align::Center).build();
        detected_row.add_suffix(&switch);
        folder_group.add(&source_row);
        folder_group.add(&detected_row);
        content.append(&folder_group);

        // 3. Where they go.
        let (target_page, content) = page("import-target");
        let group = adw::PreferencesGroup::new();
        let (new_row, as_new) = radio_row("import-new", "Create New Vault", "");
        let (old_row, as_old) = radio_row("import-existing", "Add to Existing Vault", "");
        as_old.set_group(Some(&as_new));
        as_new.set_active(true);
        group.add(&new_row);
        group.add(&old_row);
        old_row.set_visible(!targets.is_empty());
        content.append(&group);
        let name = adw::EntryRow::builder().name("import-name").title("Vault Name").activates_default(true).build();
        let typed = name.downgrade();
        let place = forms::folder_row(cx, "import-path", "Folder (Optional)", "Choose Where to Create the Vault", {
            move |parent| {
                logic::target_folder(&parent, &typed.upgrade().map(|n| n.text().to_string()).unwrap_or_default())
            }
        });
        place.set_activates_default(true);
        let new_group = adw::PreferencesGroup::new();
        new_group.add(&name);
        content.append(&new_group);
        let place_group = adw::PreferencesGroup::new();
        place_group.add(&place);
        content.append(&place_group);
        let names: Vec<&str> = targets.iter().map(|v| v.name.as_str()).collect();
        let existing = adw::ComboRow::builder()
            .name("import-existing-vault")
            .title("Vault")
            .model(&gtk::StringList::new(&names))
            .build();
        let chosen = targets.iter().position(|v| Some(&v.id) == open.as_ref()).unwrap_or(0);
        existing.set_selected(chosen as u32);
        let old_group = adw::PreferencesGroup::builder().visible(false).build();
        old_group.add(&existing);
        content.append(&old_group);

        // 4. What will be made.
        let (preview_page, preview) = page("import-preview-page");

        let pages = gtk::Stack::builder().vhomogeneous(false).vexpand(true).build();
        pages.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
        for (page, step) in [source_page, folder_page, target_page, preview_page].iter().zip(STEPS) {
            pages.add_named(page, Some(step));
        }
        let message = forms::paragraph("import-error", "");
        message.add_css_class("error");
        message.set_selectable(true);
        message.set_accessible_role(gtk::AccessibleRole::Alert);
        message.set_visible(false);
        let progress = gtk::ProgressBar::builder().name("import-progress").show_text(true).visible(false).build();
        let foot = gtk::Box::new(gtk::Orientation::Vertical, 12);
        for (part, bottom) in [(message.upcast_ref::<gtk::Widget>(), 18), (progress.upcast_ref(), 18)] {
            part.set_margin_bottom(bottom);
            part.set_margin_start(12);
            part.set_margin_end(12);
            foot.append(part);
        }
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&pages);
        content.append(&foot);
        let view = adw::ToolbarView::builder().content(&content).build();
        view.add_top_bar(&header);
        let dialog =
            adw::Dialog::builder().title("Import Vault").content_width(480).content_height(480).child(&view).build();
        dialog.set_default_widget(Some(&next));
        dialog.set_focus(Some(&next));

        let me = Rc::new(Self {
            vaults: vaults.clone(),
            storage,
            dialog,
            title,
            pages,
            back,
            next,
            spinner,
            message,
            progress,
            folder_group,
            source_row,
            detected_row,
            switch,
            as_new,
            name,
            place,
            place_group,
            new_group,
            existing,
            preview,
            targets,
            step: Cell::new(0),
            busy: Cell::new(false),
            format: Cell::new(Format::Obsidian),
            source: RefCell::default(),
            detected: RefCell::default(),
            radios: RefCell::new(radios),
        });
        me.connect(&choose, &old_group);
        me.set_format(Format::Obsidian);
        me.show_target();
        me.refresh();
        me
    }

    fn connect(self: &Rc<Self>, choose: &gtk::Button, old_group: &adw::PreferencesGroup) {
        fn on(me: &Rc<Import>, run: impl Fn(&Rc<Import>) + 'static) -> impl Fn() + 'static {
            let weak = Rc::downgrade(me);
            move || {
                if let Some(me) = weak.upgrade() {
                    run(&me);
                }
            }
        }
        let run = on(self, Self::go_back);
        self.back.connect_clicked(move |_| run());
        let run = on(self, Self::go_on);
        self.next.connect_clicked(move |_| run());
        let run = on(self, |me| {
            let me = me.clone();
            relm4::spawn_local(async move { me.choose_source().await });
        });
        choose.connect_clicked(move |_| run());
        let run = on(self, |me| {
            let other = me.detected.borrow().as_ref().map(|d| d.format);
            if let Some(format) = other {
                me.set_format(format);
                me.refresh();
                me.next.grab_focus();
            }
        });
        self.switch.connect_clicked(move |_| run());
        for (format, radio) in self.radios.borrow().iter() {
            let (weak, format) = (Rc::downgrade(self), *format);
            radio.connect_toggled(move |radio| {
                if let (true, Some(me)) = (radio.is_active(), weak.upgrade()) {
                    me.set_format(format);
                }
            });
        }
        let (run, old_group) = (on(self, Self::refresh), old_group.clone());
        let (new_group, place_group) = (self.new_group.clone(), self.place_group.clone());
        self.as_new.connect_toggled(move |as_new| {
            new_group.set_visible(as_new.is_active());
            place_group.set_visible(as_new.is_active());
            old_group.set_visible(!as_new.is_active());
            run();
        });
        for row in [&self.name, &self.place] {
            let run = on(self, |me| {
                me.show_target();
                me.refresh();
            });
            row.connect_changed(move |_| run());
        }
        let run = on(self, |me| me.show_target());
        self.existing.connect_selected_notify(move |_| run());
    }

    fn present(self: Rc<Self>, cx: &AreaCx) {
        let weak = Rc::downgrade(&self);
        let news = cx.events.subscribe(move |news| {
            if let (News::Service(AppEvent::Import(p)), Some(me)) = (news, weak.upgrade())
                && me.busy.get()
            {
                me.progress.set_fraction(p.fraction());
                me.progress.set_text(Some(&p.label()));
            }
        });
        let dialog = self.dialog.clone();
        let held = RefCell::new(Some((self, news)));
        dialog.connect_closed(move |_| drop(held.take()));
        cx.dialogs.present("import-vault-dialog", &dialog);
    }

    // ── What is shown ──────────────────────────────────────────────────────

    fn mismatch(&self) -> Option<Format> {
        self.detected.borrow().as_ref().map(|d| d.format).filter(|f| *f != self.format.get())
    }

    fn set_format(&self, format: Format) {
        self.format.set(format);
        let radio = self.radios.borrow().iter().find(|(f, _)| *f == format).map(|(_, r)| r.clone());
        if let Some(radio) = radio.filter(|r| !r.is_active()) {
            radio.set_active(true);
        }
        self.folder_group.set_title(&format!("{} Folder", source_name(format)));
        self.show_detected();
    }

    fn show_detected(&self) {
        let detected = self.detected.borrow();
        self.detected_row.set_visible(detected.is_some());
        let Some(found) = detected.as_ref() else { return };
        let name = source_name(found.format);
        let other = found.format != self.format.get();
        self.switch.set_visible(other);
        self.switch.set_label(&format!("Switch to {name}"));
        self.detected_row.set_widget_name(if other { "import-mismatch" } else { "import-detected" });
        self.detected_row.set_title(&if other {
            format!("This looks like a vault of {name}")
        } else {
            format!("Detected {name}")
        });
        self.detected_row.set_subtitle(&found.reason);
    }

    fn show_target(&self) {
        let hint = self.place.text().trim().is_empty().then(|| {
            glib::markup_escape_text(&storage_hint(self.storage.as_deref(), folder_of(&self.name.text()).as_deref()))
        });
        self.place_group.set_description(hint.as_deref());
        if let Some(vault) = self.targets.get(self.existing.selected() as usize) {
            self.existing.set_subtitle(&glib::markup_escape_text(&vault.path.display().to_string()));
        }
    }

    fn check(&self) -> Check {
        match self.step.get() {
            1 if self.source.borrow().is_none() || self.mismatch().is_some() => Check::Missing,
            2 if self.as_new.is_active() => new_vault_check(&self.name.text(), &self.place.text()),
            2 if self.targets.is_empty() => Check::Missing,
            _ => Check::Fine,
        }
    }

    fn refresh(self: &Rc<Self>) {
        let (step, busy) = (self.step.get(), self.busy.get());
        self.title.set_subtitle(&format!("Step {} of {}: {}", step + 1, STEPS.len(), STEPS[step]));
        self.back.set_label(if step == 0 { "_Cancel" } else { "_Back" });
        self.next.set_label(if step == 3 { "_Import" } else { "_Next" });
        self.next.set_widget_name(if step == 3 { "import-run" } else { "import-next" });
        let check = self.check();
        self.next.set_sensitive(!busy && check == Check::Fine);
        self.back.set_sensitive(!busy);
        self.pages.set_sensitive(!busy);
        self.spinner.set_visible(busy);
        self.dialog.set_can_close(!busy);
        self.pages.set_visible_child_name(STEPS[step]);
        self.say(if let Check::Wrong(text) = check { Some(text) } else { None });
    }

    fn say(&self, problem: Option<String>) {
        self.message.set_visible(problem.is_some());
        self.message.set_label(&problem.unwrap_or_default());
    }

    /// The work ended with this. While it ran no button could have the focus,
    /// and without it the dialog does not hear Esc.
    fn failed(&self, error: &ServiceError) {
        self.say(Some(error.to_string()));
        self.next.grab_focus();
    }

    fn set_busy(self: &Rc<Self>, busy: bool) {
        self.busy.set(busy);
        self.refresh();
    }

    fn go_to(self: &Rc<Self>, step: usize) {
        self.step.set(step);
        self.refresh();
        match step {
            1 if self.source.borrow().is_none() => drop(self.source_row.child_focus(gtk::DirectionType::TabForward)),
            2 if self.as_new.is_active() => drop(self.name.grab_focus()),
            _ => drop(self.next.grab_focus()),
        }
    }

    // ── What the person does ───────────────────────────────────────────────

    fn go_back(self: &Rc<Self>) {
        match self.step.get() {
            _ if self.busy.get() => {}
            0 => drop(self.dialog.close()),
            step => self.go_to(step - 1),
        }
    }

    fn go_on(self: &Rc<Self>) {
        if self.busy.get() || self.check() != Check::Fine {
            return;
        }
        let me = self.clone();
        match self.step.get() {
            2 => drop(relm4::spawn_local(async move { me.read_preview().await })),
            3 => drop(relm4::spawn_local(async move { me.run().await })),
            step => self.go_to(step + 1),
        }
    }

    async fn choose_source(self: &Rc<Self>) {
        let cx = self.vaults.cx();
        let title = format!("Choose {} Folder", source_name(self.format.get()));
        let pick = Pick::new(What::Folder, title).start(glib::home_dir());
        let Some(path) = cx.pick(pick).await.pop() else { return };
        self.source_row.set_title(&path.display().to_string());
        if self.name.text().is_empty() {
            self.name.set_text(&logic::default_name(&path));
        }
        self.source.replace(Some(path.clone()));
        self.detected.replace(None);
        let looked_at = path.clone();
        let found = cx.wait(move |s| s.import_detect(&looked_at)).await;
        if self.source.borrow().as_ref() != Some(&path) {
            return;
        }
        let problem = match found {
            Ok(found) => {
                self.detected.replace(found);
                None
            }
            Err(e) => Some(e.to_string()),
        };
        self.show_detected();
        self.refresh();
        if problem.is_some() {
            self.say(problem);
        }
        self.next.grab_focus();
    }

    async fn read_preview(self: &Rc<Self>) {
        let Some(source) = self.source.borrow().clone() else { return };
        let format = self.format.get();
        self.set_busy(true);
        let plan = self.vaults.cx().wait(move |s| s.import_plan(&source, format)).await;
        self.set_busy(false);
        match plan {
            Ok(report) => {
                self.show_preview(&report);
                self.go_to(3);
            }
            Err(e) => self.failed(&e),
        }
    }

    fn show_preview(&self, report: &ImportReport) {
        while let Some(child) = self.preview.first_child() {
            self.preview.remove(&child);
        }
        let group = adw::PreferencesGroup::builder().title("What Will Be Made").build();
        group.add(
            &adw::ActionRow::builder()
                .name("import-preview")
                .title(logic::summary(report))
                .use_markup(false)
                .focusable(false)
                .build(),
        );
        for detail in logic::details(report) {
            let row = adw::ExpanderRow::builder()
                .name(format!("import-{}", detail.id))
                .title(&detail.title)
                .use_markup(false)
                .build();
            for line in detail.lines {
                row.add_row(&adw::ActionRow::builder().title(line).use_markup(false).focusable(false).build());
            }
            group.add(&row);
        }
        self.preview.append(&group);
    }

    fn target(&self) -> Option<ImportTarget> {
        if !self.as_new.is_active() {
            let vault = self.targets.get(self.existing.selected() as usize)?;
            return Some(ImportTarget::Existing { vault: vault.id.clone() });
        }
        let name = self.name.text().trim().to_owned();
        let path = typed_path(&self.place.text()).or_else(|| {
            let slug = cerbo_core::vault_folder::slug(&name).ok()?;
            Some(free_folder(self.storage.as_deref()?, &slug))
        })?;
        Some(ImportTarget::New { path, name })
    }

    async fn run(self: &Rc<Self>) {
        let (Some(source), Some(target)) = (self.source.borrow().clone(), self.target()) else { return };
        let (cx, format) = (self.vaults.cx(), self.format.get());
        let mut again = false;
        self.set_busy(true);
        let done = loop {
            self.progress.set_fraction(0.0);
            self.progress.set_text(Some("Reading notes…"));
            self.progress.set_visible(true);
            let (source, target) = (source.clone(), target.clone());
            let done = cx.wait(move |s| s.import_run(&source, format, &target, again)).await;
            self.progress.set_visible(false);
            match &done {
                Err(e) if !again && e.message.contains(IMPORTED_BEFORE) => {
                    let question = Question::new("import-again", "Import Again?", "_Import Again").body(
                        "This folder was imported into the vault before. Importing it again makes a second copy of \
                         every note.",
                    );
                    if !cx.dialogs.ask(question).await {
                        break done;
                    }
                    again = true;
                }
                _ => break done,
            }
        };
        self.set_busy(false);
        match done {
            Ok(report) => {
                self.dialog.close();
                cx.send(cerbo_ui::AppMsg::ReloadVaults);
                for warning in &report.warnings {
                    cx.toast(format!("Warning: {warning}"));
                }
                if let Some(id) = report.vault.and_then(|v| v.id) {
                    self.vaults.open(id);
                }
            }
            Err(e) => self.failed(&e),
        }
    }
}
