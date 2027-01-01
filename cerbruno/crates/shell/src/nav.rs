//! Going from one object, or one vault, to another.

use std::path::PathBuf;
use std::sync::Arc;

use cerbo_core::object::ObjectType;
use cerbo_core::page;
use cerbo_core::temporary::was_temporary;
use cerbo_core::vault::Vault;
use cerbruno_backend::{Backend, Gate, Lane, Notice, ObjectList, VaultSession, no_panic};
use rune::Tx;

use crate::doc::{Doc, Undo};
use crate::frame::MAIN;
use crate::shell::Step;
use crate::{Event, Facts, Flush, How, Objects, Shell, Target};

/// What the person can go back to, and forward again.
#[derive(Default)]
pub(crate) struct Steps {
    back: Vec<Target>,
    forward: Vec<Target>,
}

/// What an empty vault starts with, and where one opens without a last page.
const FIRST_PAGE: &str = "Index";

/// How to find a vault that was asked for.
#[derive(Clone)]
pub(crate) enum Ask {
    /// The one last active in Cerbo.
    Last,
    /// The one in this folder, registered or not.
    Folder(PathBuf),
    Registered(String),
    /// The one that waited for a decision. It may be registered, and the
    /// decision may have moved it.
    Decided(Vault),
}

impl Ask {
    fn find(&self, b: &Backend) -> Result<Vault, String> {
        let registered = |id: &str| -> Result<Option<Vault>, String> {
            Ok(b.vaults()?.into_iter().find(|v| v.id == id))
        };
        match self {
            Ask::Last => b.last_vault(),
            Ask::Folder(path) => b.vault_at(path),
            Ask::Registered(id) => registered(id)?.ok_or_else(|| not_registered(id)),
            Ask::Decided(vault) => match registered(&vault.id)? {
                Some(vault) => Ok(vault),
                None => b.vault_at(&vault.path),
            },
        }
    }
}

enum Loaded {
    Open(Box<Open>),
    Gate(Vault, Gate),
}

struct Open {
    session: VaultSession,
    objects: ObjectList,
    last_page: Option<String>,
}

impl Shell {
    pub fn target(&self) -> &Target {
        &self.target
    }

    /// Show `target` once everything is saved.
    pub fn open(&mut self, target: Target, how: How, tx: &mut Tx) {
        if self.is_goal(&target) {
            let go = move |s: &mut Shell, tx: &mut Tx| s.go(target, how, tx);
            self.after_flush_step(Step::for_typing(go), tx);
        } else {
            self.after_flush(move |s, tx| s.go(target, how, tx), tx);
        }
    }

    /// The target is there: everybody hears of it, and then of its mode.
    fn opened(&mut self, target: Target, tx: &mut Tx) {
        let mode = self.mode_of(&target);
        let changed = std::mem::replace(&mut self.mode, mode) != mode;
        self.emit(Event::Opened(target.clone()), tx);
        if changed {
            self.emit(Event::ModeChanged(self.mode()), tx);
        }
        self.typing_can_go_on(&target);
    }

    pub fn can_go_back(&self) -> bool {
        self.steps.back.iter().any(|t| self.can_open(t))
    }

    pub fn can_go_forward(&self) -> bool {
        self.steps.forward.iter().any(|t| self.can_open(t))
    }

    pub fn go_back(&mut self, tx: &mut Tx) {
        self.after_flush(
            |s, tx| {
                if let Some(target) = s.next_step(|steps| &mut steps.back) {
                    s.steps.forward.extend(s.step_from());
                    s.go(target, How::Replace, tx);
                }
            },
            tx,
        );
    }

    pub fn go_forward(&mut self, tx: &mut Tx) {
        self.after_flush(
            |s, tx| {
                if let Some(target) = s.next_step(|steps| &mut steps.forward) {
                    s.steps.back.extend(s.step_from());
                    s.go(target, How::Replace, tx);
                }
            },
            tx,
        );
    }

    /// Whether the target is still there.
    fn can_open(&self, target: &Target) -> bool {
        target
            .uuid()
            .is_none_or(|uuid| self.objects.entry(uuid).is_some())
    }

    /// Take the next step of this direction, leaving out deleted objects.
    fn next_step(&mut self, list: fn(&mut Steps) -> &mut Vec<Target>) -> Option<Target> {
        while let Some(target) = list(&mut self.steps).pop() {
            if self.can_open(&target) {
                return Some(target);
            }
        }
        None
    }

    fn current_step(&self) -> Option<Target> {
        let step = !matches!(self.target, Target::Nothing | Target::Failed(_));
        step.then(|| self.target.clone())
    }

    /// Where Back and Forward go on from: a page that is still being read is a
    /// step already, or pressing twice would leave it out.
    fn step_from(&self) -> Option<Target> {
        self.going.clone().or_else(|| self.current_step())
    }

    pub(crate) fn go(&mut self, target: Target, how: How, tx: &mut Tx) {
        self.asked += 1;
        self.going = None;
        self.typing_is_for(&target);
        let Target::Object { uuid, .. } = &target else {
            return self.show(target, None, how, tx);
        };
        if self.doc.as_ref().is_some_and(|d| d.uuid() == uuid) {
            // Only another place in the open page: its text and caret stay.
            self.target = target.clone();
            return self.opened(target, tx);
        }
        match self.objects.entry(uuid) {
            Some(entry) if entry.has_page => self.read_page(target, how),
            Some(entry) if entry.object_type == ObjectType::View => {
                self.end_typing_ahead();
                self.emit(Event::ShowView(uuid.clone()), tx);
            }
            Some(_) if self.is_for_outside(&target) => {
                self.end_typing_ahead();
                self.open_outside(uuid.clone());
            }
            Some(_) => self.show(target, None, how, tx),
            // It may be so new that nobody told us yet.
            None => {
                let asked = self.asked;
                self.reload_then(move |s, tx| {
                    if s.asked != asked {
                        return;
                    }
                    if s.can_open(&target) {
                        // Again through a flush: the person may have typed on.
                        s.open(target, how, tx);
                    } else {
                        s.not_found(target.uuid().unwrap_or_default().to_owned());
                    }
                });
            }
        }
    }

    /// What is open stays open.
    fn not_found(&mut self, uuid: String) {
        self.end_typing_ahead();
        let why = move |b: &Backend| {
            if was_temporary(&b.dirs().cache_dir, &uuid) {
                "This temporary object is gone: it was deleted when Cerbo closed.".to_owned()
            } else {
                format!("Nothing in this vault has the id {uuid}.")
            }
        };
        self.spawn(Lane::Files, why, |s, why, tx| {
            if s.current_step().is_some() {
                s.fail("Cannot open", why);
            } else {
                s.show(Target::Failed(why), None, How::Replace, tx);
            }
        });
    }

    fn read_page(&mut self, target: Target, how: How) {
        let asked = self.asked;
        let uuid = target.uuid().unwrap_or_default().to_owned();
        self.going = Some(target.clone());
        self.spawn_vault(
            Lane::Files,
            // Without an answer the page would be on its way for good.
            move |_, vault| (no_panic(|| vault.read(&uuid)), uuid),
            move |s, (text, uuid), tx| {
                if s.asked != asked {
                    return;
                }
                // The person typed on in the old page meanwhile. Read again after
                // it is saved: nobody tells about changes of a page not open yet.
                if s.flush(tx) != Flush::Clean {
                    let typing = s.is_goal(&target);
                    let again = move |s: &mut Shell, _: &mut Tx| {
                        if s.asked == asked {
                            s.read_page(target, how);
                        }
                    };
                    return if typing {
                        s.after_flush_step(Step::for_typing(again), tx);
                    } else {
                        s.after_flush(again, tx);
                    };
                }
                match text {
                    Ok(text) => {
                        let edit = s.undo.take(&uuid, &text);
                        s.show(target, Some(Doc::new(uuid, text, edit)), how, tx);
                    }
                    Err(e) => s.show(Target::Failed(e), None, how, tx),
                }
            },
        );
    }

    fn show(&mut self, target: Target, mut doc: Option<Doc>, how: How, tx: &mut Tx) {
        self.typing_is_for(&target);
        if let Some(doc) = &mut doc {
            self.place_caret(&target, doc);
        }
        let same = match target.uuid() {
            Some(uuid) => self.target.uuid() == Some(uuid),
            None => self.target == target,
        };
        if how == How::Push && !same {
            self.steps.back.extend(self.current_step());
            self.steps.forward.clear();
        }
        self.going = None;
        if !same {
            // Before `Opened`: who shows it may know better at once.
            self.uneditable = false;
            if tx.text_focused() && tx.focus_within(MAIN) {
                self.field_goes(tx);
            }
            if target.about().is_none() || target.about() != self.target.about() {
                self.window.scrolled.clear();
            }
            self.save_title();
        }
        if let Some(old) = std::mem::replace(&mut self.doc, doc) {
            self.undo.keep(old);
        }
        self.target = target.clone();
        self.remember_page();
        self.opened(target, tx);
    }

    /// The vault opens with this object next time. A temporary one will be gone
    /// by then.
    fn remember_page(&mut self) {
        let Some(uuid) = self.target.uuid().map(str::to_owned) else {
            return;
        };
        if self.objects.is_temporary(&uuid) {
            return;
        }
        self.spawn_vault(
            Lane::Files,
            move |b, vault| b.remember_page(&vault.id, Some(&uuid)),
            |s, stored, _| {
                if let Err(e) = stored {
                    s.fail("Could not remember the open page", e);
                }
            },
        );
    }

    /// Open the registered vault `id`, and in it `then` or its last page. After
    /// the question of its [`Shell::gate`], `then` is still known.
    pub fn open_vault(&mut self, id: String, then: Option<Target>, tx: &mut Tx) {
        let gate = self.gate.as_ref().map(|(vault, _)| vault);
        let decided = gate.filter(|v| v.id == id).cloned();
        let then = then.or_else(|| self.after_gate.take().filter(|_| decided.is_some()));
        let vault = decided.map_or(Ask::Registered(id), Ask::Decided);
        self.after_flush(move |s, _| s.load_vault(then, vault), tx);
    }

    /// Leave the window without a vault once everything is saved, such as when
    /// the only one is removed from the list.
    pub fn close_vault(&mut self, tx: &mut Tx) {
        self.after_flush(
            |s, tx| {
                s.leave_vault(tx);
                s.look_for_vaults();
                s.emit(Event::Opened(Target::Nothing), tx);
            },
            tx,
        );
    }

    /// Follow a link to `target`, which may name the vault it is in.
    pub fn open_linked(&mut self, vault: Option<&str>, target: Target, tx: &mut Tx) {
        match vault {
            Some(id) if self.vault.as_ref().is_none_or(|v| v.id != id) => {
                self.open_vault(id.to_owned(), Some(target), tx);
            }
            _ => self.open(target, How::Push, tx),
        }
    }

    /// The vault that waits for a decision of the person, and which one.
    pub fn gate(&self) -> Option<&(Vault, Gate)> {
        self.gate.as_ref()
    }

    /// The person decided, or gave up.
    pub fn close_gate(&mut self) {
        self.gate = None;
        self.after_gate = None;
    }

    pub(crate) fn load_vault(&mut self, then: Option<Target>, vault: Ask) {
        self.next_vault = Some((vault.clone(), then.clone()));
        self.put_off = None;
        self.opening = true;
        self.loads += 1;
        let this = self.loads;
        self.spawn(
            Lane::Files,
            move |b| load(b, &vault.find(b)?),
            move |s, loaded: Result<Loaded, String>, tx| {
                if s.loads != this {
                    return;
                }
                s.opening = false;
                match loaded {
                    Ok(Loaded::Open(open)) => {
                        // The person typed on in the old vault meanwhile.
                        let late = s.flush(tx) != Flush::Clean;
                        let set = move |s: &mut Shell, tx: &mut Tx| {
                            s.next_vault = None;
                            s.set_vault(*open, then, tx);
                            if late {
                                // Nobody listened to changes until now.
                                s.reload_objects();
                            }
                        };
                        // Put off already when the app was to end.
                        s.after_flush_or(set, |s, _| s.next_vault = None, tx);
                    }
                    Ok(Loaded::Gate(vault, gate)) => {
                        s.next_vault = None;
                        // Over an open vault the question of `vaults` says it all.
                        if s.vault.is_none() {
                            s.no_vault(&gate_text(&vault, &gate), tx);
                        }
                        s.gate = Some((vault, gate));
                        s.after_gate = then;
                    }
                    Err(e) => {
                        s.next_vault = None;
                        s.no_vault(&e, tx);
                    }
                }
            },
        );
    }

    fn leave_vault(&mut self, tx: &mut Tx) {
        self.end_typing_ahead();
        if self.vault.is_some() {
            self.save_title();
            // The last chance: this vault is not open any more in a moment.
            self.write_titles();
            self.run_held(tx);
            self.emit(Event::VaultClosing, tx);
        }
        self.vault = None;
        self.uneditable = false;
        self.objects = Objects::default();
        self.close_gate();
        self.target = Target::Nothing;
        self.steps = Steps::default();
        self.going = None;
        self.doc = None;
        self.undo = Undo::default();
        self.facts = Facts::default();
    }

    fn set_vault(&mut self, open: Open, then: Option<Target>, tx: &mut Tx) {
        self.leave_vault(tx);
        self.vault = Some(Arc::new(open.session));
        self.objects = Objects::new(open.objects);
        self.emit(Event::VaultOpened, tx);
        if let Some(target) = then.or_else(|| self.first_target(open.last_page)) {
            self.go(target, How::Replace, tx);
        }
    }

    /// Where the vault opens: at its last object, or else at its index page, or
    /// else at any page.
    fn first_target(&self, last: Option<String>) -> Option<Target> {
        // It may be a kind of object that only the other app can show.
        let shows = |uuid: &String| {
            let entry = self.objects.entry(uuid);
            entry.is_some_and(|e| e.has_page || self.viewer_for(&Target::object(uuid)).is_some())
        };
        let last = last.filter(shows);
        let index = || {
            let titled = self.objects.by_title(FIRST_PAGE);
            titled.into_iter().find(|e| e.has_page)
        };
        let page = || self.objects.iter().find(|e| e.has_page);
        last.or_else(|| Some(index().or_else(page)?.uuid.clone()))
            .map(Target::object)
    }

    fn no_vault(&mut self, why: &str, tx: &mut Tx) {
        if self.vault.is_some() {
            self.fail("Could not open the vault", why);
        } else {
            self.look_for_vaults();
            self.show(Target::Failed(why.to_owned()), None, How::Replace, tx);
        }
    }

    /// Learn whether there are vaults to choose from, for the button of the
    /// toolbar.
    pub(crate) fn look_for_vaults(&mut self) {
        self.spawn(
            Lane::Files,
            |b| b.vaults().is_ok_and(|vaults| !vaults.is_empty()),
            |s, any, _| s.knows_vaults = any,
        );
    }
}

fn load(b: &Backend, vault: &Vault) -> Result<Loaded, String> {
    match b.gate(vault) {
        Gate::Ready => {}
        Gate::Refused(e) => return Err(e),
        gate => return Ok(Loaded::Gate(vault.clone(), gate)),
    }
    let session = b.open(vault)?;
    let mut objects = session.objects()?;
    if objects.vault.is_empty() {
        page::page_create(&session.ctx(), FIRST_PAGE.to_owned())?;
        objects = session.objects()?;
    }
    // The vault opens all the same when this file is broken.
    let last_page = b
        .remember_vault(&vault.id)
        .and_then(|()| b.last_page(&vault.id))
        .unwrap_or_else(|e| {
            b.notify(Notice::Warnings(vec![e]));
            None
        });
    Ok(Loaded::Open(Box::new(Open {
        session,
        objects,
        last_page,
    })))
}

fn not_registered(id: &str) -> String {
    format!("The link points to a vault that is not registered here ({id}).")
}

fn gate_text(vault: &Vault, gate: &Gate) -> String {
    let name = &vault.name;
    match gate {
        Gate::RenameFolder(r) => format!(
            "The folder of {name} must be renamed to {} first.",
            r.to.display()
        ),
        Gate::Migrate(_) => {
            format!("{name} was made by an older Cerbo and must be converted first.")
        }
        Gate::NotFetched(n) => format!(
            "The files of {name} are not here yet: it is a submodule of {}.",
            n.project.display()
        ),
        Gate::Refused(e) => e.clone(),
        Gate::Ready => String::new(),
    }
}
