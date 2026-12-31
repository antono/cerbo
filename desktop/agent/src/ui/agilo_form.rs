//! The set-up of Agilo: whose API it uses, and the key.

use super::{say, text};
use crate::logic::agilo::{self, Fields, Provider};
use crate::logic::sentence;
use crate::store::Store;
use adw::prelude::*;
use cerbo_core::agilo::AgiloSettingsView;
use cerbo_services::daemon::AgiloChange;
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AppMsg, AreaCx, Question, icons};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ABOUT: &str = "Agilo is the agent built into Cerbo. The quickest start is an OpenRouter key; it also works with \
    any OpenAI-compatible API: OpenAI, a company gateway or a local server such as Ollama.";
const KEY_NOTE: &str = "The key is stored on this computer only, readable by you alone. A new key is checked with the \
    API first, without using tokens.";

struct Inner {
    cx: AreaCx,
    store: Store,
    provider_group: adw::PreferencesGroup,
    group: adw::PreferencesGroup,
    openrouter: gtk::CheckButton,
    other: gtk::CheckButton,
    base_url: adw::EntryRow,
    model: adw::EntryRow,
    key: adw::PasswordEntryRow,
    stored_key: adw::ActionRow,
    save: gtk::Button,
    busy: gtk::Box,
    busy_text: gtk::Label,
    error: gtk::Label,
    saved: gtk::Label,
    settings: RefCell<AgiloSettingsView>,
    saving: Cell<bool>,
    typing: RefCell<Option<glib::SourceId>>,
    /// The length of the key at the last change, to tell a paste from typing.
    typed: Cell<usize>,
    /// Fields are being filled in.
    filling: Cell<bool>,
}

#[derive(Clone)]
pub struct AgiloForm(Rc<Inner>);

fn provider_row(name: &str, title: &str, group: Option<&gtk::CheckButton>) -> (adw::ActionRow, gtk::CheckButton) {
    let check = gtk::CheckButton::builder().name(name).valign(gtk::Align::Center).build();
    check.set_group(group);
    let row = adw::ActionRow::builder().name(format!("{name}-row")).title(title).activatable_widget(&check).build();
    row.add_prefix(&check);
    (row, check)
}

impl AgiloForm {
    /// `compact`: among the other settings, without the introduction.
    pub fn new(cx: &AreaCx, store: &Store, compact: bool) -> Self {
        let provider_group = adw::PreferencesGroup::builder().name("agilo-settings").build();
        provider_group.set_title(if compact { "Agilo" } else { "Set Up Agilo" });
        if !compact {
            provider_group.set_description(Some(ABOUT));
        }
        let (first, openrouter) = provider_row("agilo-provider-openrouter", "OpenRouter", None);
        let (second, other) = provider_row("agilo-provider-other", "Other API", Some(&openrouter));
        provider_group.add(&first);
        provider_group.add(&second);

        let group = adw::PreferencesGroup::builder().name("agilo-fields").build();
        group.add_css_class("agilo-fields");
        let base_url = adw::EntryRow::builder().name("agilo-base-url").title("Base URL").build();
        base_url.set_input_purpose(gtk::InputPurpose::Url);
        let model = adw::EntryRow::builder().name("agilo-model").title("Model").build();
        let key = adw::PasswordEntryRow::builder().name("agilo-api-key").title("API Key").build();
        let stored_key = adw::ActionRow::builder().name("agilo-key-hint").title("API Key").use_markup(false).build();
        stored_key.add_css_class("property");
        let remove = icon_button("agilo-key-remove", icons::DELETE, "Remove the Stored Key");
        remove.set_valign(gtk::Align::Center);
        stored_key.add_suffix(&remove);
        for row in [base_url.upcast_ref::<gtk::Widget>(), model.upcast_ref(), key.upcast_ref(), stored_key.upcast_ref()]
        {
            group.add(row);
        }
        let foot = super::column("agilo-foot", 12);
        foot.set_margin_top(12);
        let note = text("agilo-key-note", KEY_NOTE, &["dimmed", "caption"]);
        let error = text("agilo-error", "", &["error"]);
        error.set_accessible_role(gtk::AccessibleRole::Alert);
        let saved = text("agilo-saved", "Saved. New sessions use these settings.", &["success"]);
        saved.set_accessible_role(gtk::AccessibleRole::Status);
        let busy = super::row("agilo-checking", 6);
        let busy_text = text("agilo-checking-text", "", &["dimmed"]);
        busy.append(&adw::Spinner::new());
        busy.append(&busy_text);
        let save = gtk::Button::builder().name("agilo-save").label("_Save").use_underline(true).build();
        save.set_halign(gtk::Align::Center);
        for class in ["pill", "suggested-action"] {
            save.add_css_class(class);
        }
        for part in [note.upcast_ref::<gtk::Widget>(), error.upcast_ref(), saved.upcast_ref(), busy.upcast_ref()] {
            foot.append(part);
        }
        foot.append(&save);
        group.add(&foot);
        for hidden in [error.upcast_ref::<gtk::Widget>(), saved.upcast_ref(), busy.upcast_ref()] {
            hidden.set_visible(false);
        }

        let me = Self(Rc::new(Inner {
            cx: cx.clone(),
            store: store.clone(),
            provider_group,
            group,
            openrouter,
            other,
            base_url,
            model,
            key,
            stored_key,
            save,
            busy,
            busy_text,
            error,
            saved,
            settings: RefCell::new(AgiloSettingsView {
                base_url: String::new(),
                model: String::new(),
                has_key: false,
                key_hint: None,
                configured: false,
            }),
            saving: Cell::new(false),
            typing: RefCell::default(),
            typed: Cell::new(0),
            filling: Cell::new(false),
        }));
        me.0.connect(&remove);
        me.0.fill();
        let weak = Rc::downgrade(&me.0);
        cx.ask_always(
            |s| s.agilo_settings(),
            move |answer| {
                let Some(me) = weak.upgrade() else { return };
                match answer {
                    Ok(settings) => {
                        me.settings.replace(settings);
                        me.fill();
                    }
                    Err(e) => say(&me.error, Some(&sentence(&e.message))),
                }
            },
        );
        me
    }

    pub fn groups(&self) -> [adw::PreferencesGroup; 2] {
        [self.0.provider_group.clone(), self.0.group.clone()]
    }
}

impl Inner {
    fn connect(self: &Rc<Self>, remove: &gtk::Button) {
        let me = Rc::downgrade(self);
        self.openrouter.connect_toggled(move |_| {
            if let Some(me) = me.upgrade().filter(|me| !me.filling.get()) {
                say(&me.error, None);
                me.arrange();
            }
        });
        let me = Rc::downgrade(self);
        let save = move || {
            if let Some(me) = me.upgrade() {
                me.save();
            }
        };
        let press = save.clone();
        self.save.connect_clicked(move |_| press());
        for entry in [self.base_url.upcast_ref::<adw::EntryRow>(), &self.model, self.key.upcast_ref()] {
            let enter = save.clone();
            entry.connect_entry_activated(move |_| enter());
        }
        let me = Rc::downgrade(self);
        self.key.connect_changed(move |entry| {
            if let Some(me) = me.upgrade().filter(|me| !me.filling.get()) {
                me.key_typed(&entry.text());
            }
        });
        let me = Rc::downgrade(self);
        remove.connect_clicked(move |_| {
            let Some(me) = me.upgrade() else { return };
            relm4::spawn_local(async move {
                let question = Question::new("agilo-key-remove", "Remove the Key?", "_Remove")
                    .destructive()
                    .body("Agilo cannot use this API without its key. The key itself stays valid.");
                if me.cx.dialogs.ask(question).await {
                    let change = agilo::without_key(&me.settings.borrow());
                    me.store_it(change, false);
                }
            });
        });
    }

    fn provider(&self) -> Provider {
        if self.openrouter.is_active() { Provider::OpenRouter } else { Provider::Other }
    }

    /// Put the stored settings into the fields.
    fn fill(&self) {
        self.filling.set(true);
        {
            let s = self.settings.borrow();
            let provider = agilo::provider(&s);
            self.openrouter.set_active(provider == Provider::OpenRouter);
            self.other.set_active(provider == Provider::Other);
            let own = !s.base_url.is_empty() && !cerbo_core::agilo::is_openrouter(&s.base_url);
            self.base_url.set_text(if own { &s.base_url } else { agilo::OPENAI_URL });
            self.model.set_text(if own { &s.model } else { "" });
        }
        self.key.set_text("");
        self.typed.set(0);
        self.filling.set(false);
        self.arrange();
    }

    /// Show the rows this provider needs.
    fn arrange(&self) {
        let provider = self.provider();
        let has_key = agilo::has_key(&self.settings.borrow(), provider);
        let other = provider == Provider::Other;
        self.base_url.set_visible(other);
        self.model.set_visible(other);
        self.key.set_visible(!has_key);
        self.stored_key.set_visible(has_key);
        self.stored_key.set_subtitle(self.settings.borrow().key_hint.as_deref().unwrap_or("••••"));
        self.save.set_visible(other || !has_key);
        let about = match (other, has_key) {
            (true, true) => Some("The model is named as the API names it, such as gpt-4.1-mini.".to_owned()),
            (true, false) => Some(
                "The model is named as the API names it, such as gpt-4.1-mini. Leave the key empty for a local \
                 server that needs none."
                    .to_owned(),
            ),
            (false, true) => None,
            (false, false) => Some(format!(
                "Paste an API key from <a href=\"{0}\">openrouter.ai/keys</a>. Agilo starts on OpenRouter’s automatic \
                 model; pick another under “Model and Effort”.",
                agilo::OPENROUTER_KEYS
            )),
        };
        self.group.set_description(about.as_deref());
    }

    /// Save a whole key of OpenRouter by itself: at once when it was pasted,
    /// after a pause when it was typed.
    fn key_typed(self: &Rc<Self>, key: &str) {
        say(&self.error, None);
        self.saved.set_visible(false);
        if let Some(waiting) = self.typing.take() {
            waiting.remove();
        }
        let length = key.trim().chars().count();
        let pasted = length > self.typed.replace(length) + 1;
        if !agilo::saves_itself(self.provider(), key) {
            return;
        }
        let me = Rc::downgrade(self);
        let run = move || {
            if let Some(me) = me.upgrade() {
                me.typing.take();
                me.save();
            }
        };
        // Also a paste waits for the entry to end its change.
        let pause = if pasted { std::time::Duration::ZERO } else { agilo::TYPING_PAUSE };
        self.typing.replace(Some(glib::timeout_add_local_once(pause, run)));
    }

    fn save(self: &Rc<Self>) {
        if let Some(waiting) = self.typing.take() {
            waiting.remove();
        }
        if self.saving.get() {
            return;
        }
        let fields = Fields {
            provider: self.provider(),
            base_url: self.base_url.text().into(),
            model: self.model.text().into(),
            key: self.key.text().into(),
        };
        self.saved.set_visible(false);
        let change = agilo::change(&fields, &self.settings.borrow());
        match change {
            Err(problem) => say(&self.error, Some(problem)),
            Ok(change) => self.store_it(change, true),
        }
    }

    fn store_it(self: &Rc<Self>, change: AgiloChange, tell: bool) {
        self.set_saving(true, change.api_key.is_some());
        let me = self.clone();
        self.cx.write(
            move |s| s.agilo_settings_set(&change),
            move |answer| {
                me.set_saving(false, false);
                match answer {
                    Err(e) => say(&me.error, Some(&sentence(&e.message))),
                    Ok(settings) => {
                        me.settings.replace(settings);
                        me.fill();
                        me.saved.set_visible(tell);
                        // The panel turns to the chat, or lists other models.
                        me.cx.send(AppMsg::ReloadAgents);
                        me.store.agilo_saved();
                    }
                }
            },
        );
    }

    fn set_saving(&self, on: bool, checks: bool) {
        self.saving.set(on);
        self.busy.set_visible(on);
        self.busy_text.set_label(if checks { "Checking the key…" } else { "Saving…" });
        for widget in [self.save.upcast_ref::<gtk::Widget>(), self.key.upcast_ref(), self.stored_key.upcast_ref()] {
            widget.set_sensitive(!on);
        }
        if on {
            say(&self.error, None);
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(waiting) = self.typing.take() {
            waiting.remove();
        }
    }
}
