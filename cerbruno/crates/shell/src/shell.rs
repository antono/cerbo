//! The root state of the window.

use std::any::{Any, TypeId, type_name};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use cerbo_core::object::ObjectType;
use cerbo_core::ui_settings::{self, UiSettings};
use cerbo_core::vault::Vault;
use cerbruno_backend::{Backend, Gate, Lane, LinkStatus, Notice, VaultSession};
use rune::{TextEdit, Tx};

use crate::ahead::Ahead;
use crate::commands::ACTIONS;
use crate::doc::{Doc, Undo};
use crate::header::{TitleEdit, Titles};
use crate::nav::{Ask, Steps};
use crate::talk::{Talk, Then};
use crate::window::Window;
use crate::{
    Act, Action, Confirm, DocState, Event, Facts, Flush, Images, Mode, Objects, Plugin, QuitCheck,
    Services, Target, Toast, ToastKind,
};

/// How long leaving a page, a vault or the app waits for the last save.
const LEAVING: Duration = Duration::from_secs(5);
/// How many letters of a text that is in no page a question shows.
const QUOTED: usize = 300;
/// How long a snapshot waits for each piece of work.
const LOADING: Duration = Duration::from_secs(30);

/// What to show first.
#[derive(Debug, Clone, Default)]
pub struct Start {
    pub vault: VaultChoice,
    /// The uuid of an object of that vault.
    pub page: Option<String>,
    /// Finish loading before the first frame. For snapshots, which draw one
    /// frame and exit.
    pub wait: bool,
    /// The app runs on a phone, see [`Shell::is_mobile`].
    pub mobile: bool,
}

#[derive(Debug, Clone, Default)]
pub enum VaultChoice {
    /// The vault last active in Cerbo.
    #[default]
    Last,
    /// The vault in this folder, registered or not.
    Folder(PathBuf),
}

/// Runs on the window's thread with the answer of a job.
type Done = Box<dyn FnOnce(&mut Shell, &mut Tx) + Send>;

/// What runs once everything is saved, and what runs instead if not.
pub(crate) struct Step {
    then: Then,
    failed: Then,
    /// It opens the object that waits for what was typed, so it runs even when
    /// the app is about to end.
    typing: bool,
}

impl Step {
    /// `then` opens the object that waits for what was typed.
    pub fn for_typing(then: impl FnOnce(&mut Shell, &mut Tx) + 'static) -> Step {
        Step {
            then: Box::new(then),
            failed: Box::new(|s, _| s.end_typing_ahead()),
            typing: true,
        }
    }
}

#[derive(Default)]
struct Flushing {
    then: Vec<Step>,
    /// The window closes after that. A failure is a question then, not an end.
    leaving: Option<Act>,
    until: Option<Instant>,
    /// What was typed ahead got its object only now, and is saved once more.
    delivers: bool,
}

pub struct Shell {
    pub(crate) backend: Backend,
    plugins: &'static [&'static Plugin],
    states: HashMap<TypeId, Box<dyn Any>>,

    answers: (Sender<Done>, Receiver<Done>),
    /// Jobs whose answer has not come yet.
    running: usize,
    wait: bool,
    mobile: bool,
    /// The window's clock at the last poll.
    pub(crate) clock: f64,

    pub(crate) vault: Option<Arc<VaultSession>>,
    pub(crate) objects: Objects,
    /// A vault that cannot open before the person decided something.
    pub(crate) gate: Option<(Vault, Gate)>,
    /// What was to be opened in that vault.
    pub(crate) after_gate: Option<Target>,
    /// A vault is being opened.
    pub(crate) opening: bool,
    /// Counts the vaults that were asked for, and the end of the app; only the
    /// last one counts.
    pub(crate) loads: u64,
    /// The vault that was asked for and is not open yet, and what to open in it.
    pub(crate) next_vault: Option<(Ask, Option<Target>)>,
    /// The same, put off because the app was to end. It opens after all when the
    /// person stays.
    pub(crate) put_off: Option<(Ask, Option<Target>)>,
    /// There are vaults to choose from. Only looked up while none is open.
    pub(crate) knows_vaults: bool,

    pub(crate) target: Target,
    pub(crate) steps: Steps,
    /// The page that is being read and will be the target.
    pub(crate) going: Option<Target>,
    /// Counts requests to show something; only the last one is shown.
    pub(crate) asked: u64,
    pub(crate) mode: Mode,
    /// The open object cannot be edited, such as a damaged canvas.
    pub(crate) uneditable: bool,
    /// What the person types for an object that is not open yet.
    pub(crate) ahead: Ahead,
    pub(crate) window: Window,
    pub(crate) title_edit: Option<TitleEdit>,
    pub(crate) titles: Titles,

    pub(crate) doc: Option<Doc>,
    pub(crate) undo: Undo,
    flushing: Option<Flushing>,
    holds: Arc<AtomicUsize>,
    /// What waits for the end of the last hold.
    held: Vec<Then>,

    pub(crate) talk: Talk,
    link: LinkStatus,
    pub(crate) facts: Facts,
    services: Services,
    settings: UiSettings,
    images: Images,
    /// Formulas are drawn in the background and wake this window when they are
    /// there.
    math: rune_kit::math::Client,
}

/// Pages open for reading. Where nothing shows a page for reading, such as in
/// a test of one feature, they open for writing.
fn first_mode(plugins: &[&Plugin]) -> Mode {
    let mut viewers = plugins.iter().flat_map(|p| p.viewers);
    if viewers.any(|v| v.id == "read") {
        Mode::Read
    } else {
        Mode::Write
    }
}

impl Shell {
    pub fn new(backend: Backend, plugins: &'static [&'static Plugin], start: Start) -> Shell {
        // Read before there is a window, which would otherwise jump from the
        // default layout to the stored one.
        let settings = ui_settings::load_ui_settings(backend.dirs());
        let wake = backend.clone();
        let mut shell = Shell {
            link: backend.daemon().status(),
            backend,
            plugins,
            states: HashMap::new(),
            answers: channel(),
            running: 0,
            wait: start.wait,
            mobile: start.mobile,
            clock: 0.0,
            vault: None,
            objects: Objects::default(),
            gate: None,
            after_gate: None,
            opening: false,
            loads: 0,
            next_vault: None,
            put_off: None,
            knows_vaults: false,
            target: Target::Nothing,
            steps: Steps::default(),
            going: None,
            asked: 0,
            mode: first_mode(plugins),
            uneditable: false,
            ahead: Ahead::default(),
            window: Window::new(settings.as_ref().unwrap_or(&UiSettings::default())),
            title_edit: None,
            titles: Titles::default(),
            doc: None,
            undo: Undo::default(),
            flushing: None,
            holds: Arc::default(),
            held: Vec::new(),
            talk: Talk::default(),
            facts: Facts::default(),
            services: Services::default(),
            settings: UiSettings::default(),
            images: Images::new(Arc::new(move || wake.wake())),
            math: rune_kit::math::Client::default(),
        };
        match settings {
            Ok(settings) => shell.settings = settings,
            Err(e) => shell.fail("Could not read the settings", e),
        }
        for plugin in plugins {
            (plugin.init)(&mut shell);
        }
        let first = start.page.map(Target::object);
        let vault = match start.vault {
            VaultChoice::Last => Ask::Last,
            VaultChoice::Folder(path) => Ask::Folder(path),
        };
        shell.load_vault(first, vault);
        shell
    }

    /// The window is there: `wake` makes it look for news.
    pub(crate) fn set_waker(&mut self, wake: rune::Waker) {
        self.math.set_waker(wake.clone());
        self.backend.set_waker(wake);
    }

    // Feature state, one value per type.

    pub fn insert<T: 'static>(&mut self, state: T) {
        self.states.insert(TypeId::of::<T>(), Box::new(state));
    }

    /// Panics when no plugin inserted a `T`.
    pub fn get<T: 'static>(&self) -> &T {
        self.states
            .get(&TypeId::of::<T>())
            .and_then(|s| s.downcast_ref())
            .unwrap_or_else(|| missing::<T>())
    }

    pub fn get_mut<T: 'static>(&mut self) -> &mut T {
        self.states
            .get_mut(&TypeId::of::<T>())
            .and_then(|s| s.downcast_mut())
            .unwrap_or_else(|| missing::<T>())
    }

    /// Both at once: `T` is taken out while `f` runs, so do not nest it for one
    /// `T`.
    pub fn with<T: 'static, R>(&mut self, f: impl FnOnce(&mut T, &mut Shell) -> R) -> R {
        let mut state = self
            .states
            .remove(&TypeId::of::<T>())
            .unwrap_or_else(|| missing::<T>());
        let result = f(state.downcast_mut().expect("the key is its type"), self);
        self.states.insert(TypeId::of::<T>(), state);
        result
    }

    // Plugins.

    pub fn plugins(&self) -> &'static [&'static Plugin] {
        self.plugins
    }

    /// Every action, for menus, command mode and the help.
    pub fn actions(&self) -> impl Iterator<Item = &'static Action> + use<> {
        let plugins = self.plugins.iter().flat_map(|p| p.actions);
        ACTIONS.iter().chain(plugins)
    }

    /// Whether the app runs on a phone: it has no window to close, its vaults
    /// are in its own storage, and folders of other programs are out of reach.
    /// Not whether the window is small or used with fingers.
    pub fn is_mobile(&self) -> bool {
        self.mobile
    }

    // Vault, objects, navigation.

    pub fn vault(&self) -> Option<&Arc<VaultSession>> {
        self.vault.as_ref()
    }

    /// Whether a vault is being read, while the one before it still shows.
    pub fn is_opening_vault(&self) -> bool {
        self.opening
    }

    pub fn objects(&self) -> &Objects {
        &self.objects
    }

    /// Read the objects again after a change of ours. Ends in
    /// [`Event::ObjectsChanged`].
    pub fn reload_objects(&mut self) {
        self.reload_then(|_, _| {});
    }

    pub(crate) fn reload_then(&mut self, then: impl FnOnce(&mut Shell, &mut Tx) + Send + 'static) {
        self.spawn_vault(
            Lane::Files,
            |_, vault| vault.objects(),
            |s, objects, tx| {
                match objects {
                    Ok(list) => {
                        let old = std::mem::replace(&mut s.objects, Objects::new(list));
                        s.tell_if_gone(&old);
                        if ontologies(&old).ne(ontologies(&s.objects)) {
                            s.emit(Event::PrefixesChanged, tx);
                        }
                        s.emit(Event::ObjectsChanged, tx);
                    }
                    Err(e) => s.fail("Could not read the vault", e),
                }
                then(s, tx);
            },
        );
    }

    /// Another program, a sync or an agent may have deleted the open object. The
    /// window goes on somewhere else then, so the person is told why.
    fn tell_if_gone(&mut self, old: &Objects) {
        let Some(uuid) = self.target.uuid() else {
            return;
        };
        // Whoever deletes it here is on the way to another object already.
        let leaves = self.going.is_some() || self.flushing.is_some();
        if leaves || old.entry(uuid).is_none() || self.objects.entry(uuid).is_some() {
            return;
        }
        let title = format!("“{}” is not in the vault any more", old.label(uuid));
        let detail = if self.is_unsaved() {
            "What you typed is still here."
        } else {
            ""
        };
        self.toast(Toast {
            title,
            detail: detail.to_owned(),
            ..Toast::default()
        });
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: Mode, tx: &mut Tx) {
        if self.mode != mode {
            self.mode = mode;
            if mode == Mode::Read {
                self.page_field_goes(tx);
            }
            self.emit(Event::ModeChanged(mode), tx);
        }
    }

    /// Whether the open object can be edited at all, so that a switch to Write
    /// mode makes sense.
    pub fn can_edit(&self) -> bool {
        !self.uneditable
    }

    /// The feature that shows the open object found out that it cannot be
    /// edited, or that it can again. Holds until something else is open.
    pub fn set_uneditable(&mut self, yes: bool) {
        self.uneditable = yes;
    }

    // Background work.

    /// Run `work` on `lane`, then `done` with its result on the window's thread.
    /// If `work` panics, the person is told and `done` never runs.
    pub fn spawn<T: Send + 'static>(
        &mut self,
        lane: Lane,
        work: impl FnOnce(&Backend) -> T + Send + 'static,
        done: impl FnOnce(&mut Shell, T, &mut Tx) + Send + 'static,
    ) {
        self.running += 1;
        let answer = Answer {
            to: self.answers.0.clone(),
            done: None,
        };
        self.backend.run(lane, move |backend| {
            let result = work(backend);
            answer.give(Box::new(move |s, tx| done(s, result, tx)));
        });
    }

    /// For the open vault; does nothing without one. `done` is dropped if
    /// another vault is open by then.
    pub fn spawn_vault<T: Send + 'static>(
        &mut self,
        lane: Lane,
        work: impl FnOnce(&Backend, &VaultSession) -> T + Send + 'static,
        done: impl FnOnce(&mut Shell, T, &mut Tx) + Send + 'static,
    ) {
        let Some(vault) = self.vault.clone() else {
            return;
        };
        let asked_for = vault.clone();
        self.spawn(
            lane,
            move |backend| work(backend, &vault),
            move |s, result, tx| {
                if s.vault.as_ref().is_some_and(|v| Arc::ptr_eq(v, &asked_for)) {
                    done(s, result, tx);
                }
            },
        );
    }

    // Leaving safely.

    /// Run `then` once every plugin and the page are saved. A failure stops it
    /// and is shown.
    pub fn after_flush(&mut self, then: impl FnOnce(&mut Shell, &mut Tx) + 'static, tx: &mut Tx) {
        self.after_flush_or(then, |_, _| {}, tx);
    }

    /// [`Shell::after_flush`], but `failed` runs when not everything could be
    /// saved, also when the person is asked then whether to quit. One of the
    /// two always runs.
    pub fn after_flush_or(
        &mut self,
        then: impl FnOnce(&mut Shell, &mut Tx) + 'static,
        failed: impl FnOnce(&mut Shell, &mut Tx) + 'static,
        tx: &mut Tx,
    ) {
        let step = Step {
            then: Box::new(then),
            failed: Box::new(failed),
            typing: false,
        };
        self.after_flush_step(step, tx);
    }

    pub(crate) fn after_flush_step(&mut self, step: Step, tx: &mut Tx) {
        self.save_open();
        self.flushing.get_or_insert_default().then.push(step);
        self.tick_flush(tx);
    }

    /// Whether the app is about to end, as soon as everything is saved.
    pub(crate) fn is_leaving(&self) -> bool {
        let flushing = self.flushing.as_ref();
        flushing.is_some_and(|f| f.leaving.is_some())
    }

    /// Start saving what the person has open, without a pause after typing.
    fn save_open(&mut self) {
        self.save_title();
        self.doc_save_now();
    }

    /// Start saving everything: a phone may end an app in the background
    /// without a word.
    pub(crate) fn save_in_background(&mut self, tx: &mut Tx) {
        // Rune does this in the next frame, which an app in the background may
        // never draw.
        if let Some(title) = &mut self.title_edit {
            title.edit.finish_composition();
        }
        if self.doc_edit().is_some_and(TextEdit::finish_composition) {
            self.doc_typed(tx);
        }
        self.save_open();
        self.flush(tx);
    }

    /// Start saving what is not saved yet. The person is told of a failure by
    /// the caller.
    pub(crate) fn flush(&mut self, tx: &mut Tx) -> Flush {
        let (saving, failed) = self.flush_parts(tx);
        match failed {
            Some(why) => Flush::Failed(why),
            None if saving => Flush::Saving,
            None => Flush::Clean,
        }
    }

    /// Whether anything is still being saved, and why something else is not.
    fn flush_parts(&mut self, tx: &mut Tx) -> (bool, Option<String>) {
        let (mut saving, mut failed) = (!self.held.is_empty(), None);
        let mut add = |part: Flush| match part {
            Flush::Clean => {}
            Flush::Saving => saving = true,
            Flush::Failed(why) => failed = Some(why),
        };
        add(self.titles_flush());
        add(self.doc_flush());
        for flush in self.plugins.iter().filter_map(|p| p.flush) {
            add(flush(self, tx));
        }
        (saving, failed)
    }

    /// True when something came of it.
    fn tick_flush(&mut self, tx: &mut Tx) -> bool {
        let Some(mut flushing) = self.flushing.take() else {
            return false;
        };
        let now = Instant::now();
        let until = *flushing.until.get_or_insert(now + LEAVING);
        let left = until.saturating_duration_since(now);
        let why = match self.flush(tx) {
            Flush::Clean if flushing.leaving.is_none() => {
                for step in flushing.then {
                    (step.then)(self, tx);
                }
                return true;
            }
            Flush::Clean if self.has_typed_ahead() && !left.is_zero() => {
                return self.deliver(flushing, left, tx);
            }
            Flush::Clean if std::mem::take(&mut flushing.delivers) => {
                self.save_open();
                self.flushing = Some(flushing);
                return self.tick_flush(tx);
            }
            Flush::Clean => None,
            Flush::Saving if !left.is_zero() => {
                tx.wake_at(self.clock + left.as_secs_f64());
                self.flushing = Some(flushing);
                return false;
            }
            Flush::Saving if self.saves_held() => {
                self.end_holds();
                flushing.until = None;
                self.flushing = Some(flushing);
                return self.tick_flush(tx);
            }
            Flush::Saving => Some("Saving takes too long.".to_owned()),
            Flush::Failed(why) => Some(why),
        };
        if let Some(leave) = flushing.leaving {
            let words = self.undelivered().map(|words| {
                let words = shorten(&words);
                format!("What you typed is in no page: “{words}”")
            });
            let whys: Vec<_> = why.into_iter().chain(words).collect();
            if whys.is_empty() {
                // The app ends, so nothing else begins.
                for step in flushing.then {
                    (step.failed)(self, tx);
                }
                leave(self, tx);
                return true;
            }
            self.going = None;
            let ask = Confirm {
                title: "Quit without saving?".into(),
                text: format!("Not everything is saved: {}", whys.join(" ")),
                yes: "Quit anyway".into(),
                danger: true,
            };
            self.confirm(ask, leave);
        } else {
            self.going = None;
            let why = why.unwrap_or_default();
            if self.doc.as_ref().is_some_and(Doc::has_problem) {
                // The page has the ways out beside it, for as long as this lasts.
                self.toast(Toast {
                    title: "This page is not saved".into(),
                    detail: why,
                    ..Toast::default()
                });
            } else {
                self.fail("Not everything is saved", why);
            }
        }
        for step in flushing.then {
            (step.failed)(self, tx);
        }
        true
    }

    /// The app ends, but what was typed ahead is in no object yet: that one
    /// still opens and takes it. Everything else has no time any more.
    fn deliver(&mut self, mut flushing: Flushing, left: Duration, tx: &mut Tx) -> bool {
        let steps = flushing.then.into_iter();
        let (opens, others): (Vec<_>, Vec<_>) = steps.partition(|step| step.typing);
        flushing.then = others;
        flushing.delivers = true;
        self.flushing = Some(flushing);
        tx.wake_at(self.clock + left.as_secs_f64());
        let any = !opens.is_empty();
        for step in opens {
            (step.then)(self, tx);
        }
        any
    }

    /// The system asks to close the window. Whether it can close now; if not,
    /// the person is asked or everything is being saved.
    pub(crate) fn close_requested(&mut self, tx: &mut Tx) -> bool {
        // Once more while it asks means "Quit".
        let agreed = std::mem::take(&mut self.talk.quitting);
        if !agreed && self.quit_checks().next().is_some() {
            self.ask_quit(tx);
            return false;
        }
        self.save_open();
        if !agreed && !self.has_typed_ahead() && self.flush(tx) == Flush::Clean {
            return true;
        }
        // What is saved now is new to git, so go the way of every other quit.
        self.leave(self.services().quit, tx);
        false
    }

    /// What features have to say before the app quits.
    pub(crate) fn quit_checks(&self) -> impl Iterator<Item = &QuitCheck> {
        let checks = self.services.quit_checks.iter();
        checks.filter(|c| (c.applies)(self))
    }

    /// Run `then`, which closes the window, once everything is saved or the
    /// person does not mind.
    pub(crate) fn leave(&mut self, then: Act, tx: &mut Tx) {
        self.save_open();
        // A vault that is still loading must not open now: what `then` starts
        // for this one, such as a commit, would never be answered.
        self.loads += 1;
        self.opening = false;
        self.put_off = self.next_vault.take().or(self.put_off.take());
        self.flushing.get_or_insert_default().leaving = Some(then);
        self.tick_flush(tx);
    }

    /// The person stays after all, so the vault that was on its way opens.
    pub(crate) fn stay(&mut self) {
        if self.is_leaving() {
            return;
        }
        if let Some((vault, then)) = self.put_off.take() {
            self.load_vault(then, vault);
        }
    }

    /// The app ends, maybe without having asked: save what can still be saved.
    pub(crate) fn last_save(&mut self, tx: &mut Tx) {
        self.end_holds();
        self.run_held(tx);
        self.save_open();
        let until = Instant::now() + LEAVING;
        // What cannot be saved must not cost what still can. The keys come
        // first: they may change the page.
        while self.last_keys(tx) | self.flush_parts(tx).0 {
            let left = until.saturating_duration_since(Instant::now());
            match self.answers.1.recv_timeout(left) {
                Ok(done) => self.answered(done, tx),
                Err(_) => break,
            }
        }
        let size = self.save_size();
        let left = until.saturating_duration_since(Instant::now());
        self.backend.finish_files(left);
        // Nobody can see a message any more.
        for error in [size, self.backend.quit()]
            .into_iter()
            .filter_map(Result::err)
        {
            eprintln!("cerbruno: {error}");
        }
    }

    /// Save although git still runs: the person does not wait any longer. A
    /// page git changed meanwhile is not overwritten, as each save compares.
    fn end_holds(&mut self) {
        self.holds = Arc::default();
        // For what `poll` does then.
        self.backend.wake();
    }

    /// Run `then` now, or when the last hold ends: for a step that writes into
    /// the vault once, such as making a page.
    pub fn after_hold(&mut self, then: impl FnOnce(&mut Shell, &mut Tx) + 'static, tx: &mut Tx) {
        if self.saves_held() {
            self.held.push(Box::new(then));
        } else {
            then(self, tx);
        }
    }

    pub(crate) fn run_held(&mut self, tx: &mut Tx) -> bool {
        let held = std::mem::take(&mut self.held);
        let any = !held.is_empty();
        for then in held {
            then(self, tx);
        }
        any
    }

    /// Keep saves waiting while a git operation of ours runs. Somebody who
    /// leaves the page or the app waits for it 5 s at most.
    pub fn hold_saves(&mut self, why: &'static str) -> SaveHold {
        self.holds.fetch_add(1, Ordering::SeqCst);
        SaveHold {
            why,
            holds: self.holds.clone(),
            backend: self.backend.clone(),
        }
    }

    /// Whether saves must wait. A feature with files of its own looks here before
    /// it writes; the end of the last hold wakes the window, and so its `tick`.
    pub fn saves_held(&self) -> bool {
        self.holds.load(Ordering::SeqCst) > 0
    }

    // The daemon.

    /// Whether the daemon can be reached. A change comes as [`Event::Link`].
    pub fn link(&self) -> &LinkStatus {
        &self.link
    }

    /// Try to reach the daemon now, not after the usual wait.
    pub fn retry_link(&self) {
        self.backend.daemon().retry();
    }

    // What features tell each other.

    /// A feature changed files of the open vault itself: others who look at the
    /// files, such as `git`, learn it from [`Event::VaultWritten`].
    pub fn written(&mut self, tx: &mut Tx) {
        self.emit(Event::VaultWritten, tx);
    }

    pub fn emit(&mut self, event: Event, tx: &mut Tx) {
        if matches!(event, Event::EditTitle) {
            self.edit_title(tx);
        }
        for on_event in self.plugins.iter().filter_map(|p| p.on_event) {
            on_event(self, &event, tx);
        }
    }

    pub fn facts(&self) -> &Facts {
        &self.facts
    }

    pub fn facts_mut(&mut self) -> &mut Facts {
        &mut self.facts
    }

    pub fn services(&self) -> &Services {
        &self.services
    }

    pub fn services_mut(&mut self) -> &mut Services {
        &mut self.services
    }

    pub fn settings(&self) -> &UiSettings {
        &self.settings
    }

    /// Change the settings now, and in the file soon after.
    pub fn change_settings(&mut self, change: impl Fn(&mut UiSettings) + Send + 'static) {
        change(&mut self.settings);
        self.spawn(
            Lane::Files,
            |b| store(b, change),
            |s, stored, _| {
                if let Err(e) = stored {
                    s.fail("Could not save the settings", e);
                }
            },
        );
    }

    /// [`Shell::change_settings`] when no job can run any more.
    pub(crate) fn store_settings(&self, change: impl Fn(&mut UiSettings)) -> Result<(), String> {
        store(&self.backend, change)
    }

    /// Pictures decoded once and shared by every feature.
    pub fn images(&self) -> &Images {
        &self.images
    }

    // The window's thread.

    fn answered(&mut self, done: Done, tx: &mut Tx) {
        self.running -= 1;
        done(self, tx);
    }

    pub(crate) fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        self.clock = clock;
        let mut changed = false;
        if std::mem::take(&mut self.wait) {
            while self.running > 0 {
                let Ok(done) = self.answers.1.recv_timeout(LOADING) else {
                    break;
                };
                self.answered(done, tx);
            }
            changed = true;
        }
        while let Ok(done) = self.answers.1.try_recv() {
            self.answered(done, tx);
            changed = true;
        }
        changed |= self.math.changed();
        while let Some(notice) = self.backend.next_notice() {
            self.noticed(notice, tx);
            changed = true;
        }
        if !self.saves_held() {
            changed |= self.run_held(tx);
        }
        changed |= self.tick_titles();
        changed |= self.tick_doc();
        changed |= self.tick_window(tx);
        for tick in self.plugins.iter().filter_map(|p| p.tick) {
            changed |= tick(self, clock, tx);
        }
        changed |= self.tick_flush(tx);
        changed |= self.tick_ahead(tx);
        changed | self.tick_toasts(tx)
    }

    fn noticed(&mut self, notice: Notice, tx: &mut Tx) {
        let open = |s: &Shell, id: &str| s.vault.as_ref().is_some_and(|v| v.id == id);
        match notice {
            Notice::ObjectsChanged { vault } if open(self, &vault) => self.reload_objects(),
            Notice::FilesChanged { vault, uuids } if open(self, &vault) => {
                if self
                    .doc
                    .as_ref()
                    .is_some_and(|d| uuids.iter().any(|u| u == d.uuid()))
                {
                    self.doc_look_at_disk(tx);
                }
                let is_ontology = |uuid: &String| ontologies(&self.objects).any(|(o, _)| o == uuid);
                let prefixes = uuids.iter().any(is_ontology);
                self.emit(Event::FilesChanged(uuids), tx);
                if prefixes {
                    self.emit(Event::PrefixesChanged, tx);
                }
            }
            Notice::ObjectsChanged { .. } | Notice::FilesChanged { .. } => {}
            Notice::Link(status) => {
                if let LinkStatus::Connected {
                    note: Some(note), ..
                } = &status
                {
                    self.toast(Toast {
                        title: note.clone(),
                        ..Toast::default()
                    });
                }
                self.link = status.clone();
                self.emit(Event::Link(status), tx);
            }
            Notice::Daemon(event) => self.emit(Event::Daemon(*event), tx),
            Notice::Warnings(warnings) => self.toast(Toast {
                kind: ToastKind::Warning,
                title: "Done, but not everything".into(),
                detail: warnings.join("\n"),
                action: None,
            }),
            Notice::JobFailed(why) => self.fail("Something went wrong inside cerbruno", why),
        }
    }

    /// Whether the page is being saved or still to be saved.
    pub fn is_saving(&self) -> bool {
        self.doc
            .as_ref()
            .is_some_and(|d| matches!(d.state(), DocState::Edited | DocState::Saving))
    }

    /// Whether the page has changes that are not on disk, for any reason.
    pub(crate) fn is_unsaved(&self) -> bool {
        self.doc
            .as_ref()
            .is_some_and(|d| *d.state() != DocState::Clean)
    }
}

/// What tells whether the vocabularies are others than before.
fn ontologies(objects: &Objects) -> impl Iterator<Item = (&String, &String)> {
    let all = objects.iter();
    all.filter(|e| e.object_type == ObjectType::Ontology)
        .map(|e| (&e.uuid, &e.title))
}

/// The beginning of a long text, for a question.
fn shorten(text: &str) -> String {
    match text.char_indices().nth(QUOTED) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// Change the file itself, not write over it: the other Cerbo app shares it.
fn store(backend: &Backend, change: impl Fn(&mut UiSettings)) -> Result<(), String> {
    let mut settings = ui_settings::load_ui_settings(backend.dirs())?;
    change(&mut settings);
    ui_settings::save_ui_settings(backend.dirs(), &settings)
}

/// Sends the answer of a job, or an empty one when the job panicked, so that
/// `running` stays right.
struct Answer {
    to: Sender<Done>,
    done: Option<Done>,
}

impl Answer {
    fn give(mut self, done: Done) {
        self.done = Some(done);
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        let done = self.done.take().unwrap_or_else(|| Box::new(|_, _| {}));
        // Fails only when the window is gone.
        self.to.send(done).ok();
    }
}

/// Saves wait until this is dropped, on any thread.
pub struct SaveHold {
    why: &'static str,
    holds: Arc<AtomicUsize>,
    backend: Backend,
}

impl SaveHold {
    pub fn why(&self) -> &'static str {
        self.why
    }
}

impl Drop for SaveHold {
    fn drop(&mut self) {
        self.holds.fetch_sub(1, Ordering::SeqCst);
        self.backend.wake();
    }
}

fn missing<T>() -> ! {
    panic!("no plugin inserted {}", type_name::<T>())
}
