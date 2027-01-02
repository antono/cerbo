//! Canvases: their state, and how a change gets to the file. The board on
//! screen is changed at once; what makes it out of the saved one is sent to
//! core soon after.

mod board;
mod camera;
mod cards;
mod dialogs;
mod input;
mod view;

use std::collections::{BTreeMap, HashMap};

use cerbo_core::canvas::{Canvas, CanvasObject, STALE_VERSION, canvas_read};
use cerbo_core::canvas_edit::{CanvasOp, canvas_edit};
use cerbo_core::object::ObjectType;
use cerbo_core::{CerboContext, page, uri};
use cerbruno_backend::{index, no_panic};
use cerbruno_shell::{Event, Flush, Lane, Mode, Shell, Target, Viewer};
use rune::Tx;

use board::Picked;
use camera::Camera;
use dialogs::Dialog;
use input::Gesture;

pub const VIEWER: Viewer = Viewer {
    id: "canvas",
    fits,
    view: view::view,
    header: Some(crate::header),
    tabs: &["links", "agent", "history"],
};

pub use dialogs::overlay;
pub use input::on_key;

/// How long after the last change it is saved, in seconds.
const SAVE_AFTER: f64 = 0.5;

const CHANGED_ELSEWHERE: &str = "The canvas was changed elsewhere";

/// The open canvas and what the person does on it.
#[derive(Default)]
struct Canvases {
    uuid: Option<String>,
    /// As it is saved, as far as we know.
    base: Option<CanvasObject>,
    /// As it is on screen.
    board: Canvas,
    /// Why it cannot be read.
    unreadable: Option<String>,
    /// What went wrong last.
    message: Option<String>,
    /// That was a save, so the board has changes the file has not.
    failed: bool,

    camera: Camera,
    /// The width and height of the board on screen; none before it is drawn.
    area: Option<[f64; 2]>,
    /// The whole board was brought into view once.
    fitted: bool,

    selected: Picked,
    /// The card under the pointer.
    hovered: Option<String>,
    gesture: Option<Gesture>,
    dialog: Option<Dialog>,

    /// The board changed since the last tick.
    touched: bool,
    save_at: Option<f64>,
    saving: bool,
    /// The version and the operations of the last save. One that changed
    /// nothing is not sent again and again.
    sent: Option<(String, Vec<CanvasOp>)>,
    /// Somebody waited for the save since the last tick, to leave the canvas.
    awaited: bool,
    /// What stops who waited for it.
    lost: Option<Lost>,
    /// The file changed and was not read again yet.
    stale: bool,

    /// The start of each note that has a card.
    excerpts: HashMap<String, String>,
    prefixes: BTreeMap<String, String>,
}

/// What went wrong with a save that somebody waited for.
enum Lost {
    /// Nothing is saved. The bar above the board says why too.
    All(String),
    /// It is saved, but this of it has no place in the file.
    Part(String),
}

impl Canvases {
    /// Whether nothing waits, so that the board may be replaced.
    fn is_free(&self) -> bool {
        let busy = self.touched || self.saving || self.save_at.is_some();
        !busy && self.gesture.is_none() && self.dialog.is_none() && self.unsaved().is_empty()
    }

    fn unsaved(&self) -> Vec<CanvasOp> {
        let base = self.base.as_ref();
        base.map_or_else(Vec::new, |base| board::ops(&base.canvas, &self.board))
    }

    /// Bring the whole board into view.
    fn fit(&mut self) {
        if let (Some(all), Some(area)) = (board::bounds(&self.board), self.area) {
            self.camera = Camera::around(all, area);
        }
    }

    fn fit_once(&mut self) {
        if !self.fitted && self.base.is_some() && self.area.is_some() {
            self.fitted = true;
            self.fit();
        }
    }

    /// Show the saved canvas. What is selected stays so if it is still there.
    fn adopt(&mut self, saved: CanvasObject) {
        self.board = saved.canvas.clone();
        self.base = Some(saved);
        self.gesture = None;
        self.selected.keep_in(&self.board);
        self.fit_once();
    }

    /// Go on from what was saved, when `sent` was the board that was to be.
    /// What the person did since stays. Returns what of it has no place.
    fn go_on(&mut self, sent: &Canvas, saved: CanvasObject) -> Vec<String> {
        let mut lost = Vec::new();
        if saved.canvas != *sent {
            (self.board, lost) = board::rebased(sent, &self.board, &saved.canvas);
            if let Some(gesture) = &mut self.gesture {
                (gesture.before, _) = board::rebased(sent, &gesture.before, &saved.canvas);
            }
            self.selected.keep_in(&self.board);
        }
        self.base = Some(saved);
        self.is_well();
        // The person may have gone on.
        self.touched = true;
        lost
    }

    /// Nothing is unsaved because of an error.
    fn is_well(&mut self) {
        self.message = None;
        self.failed = false;
    }
}

fn state(s: &Shell) -> &Canvases {
    s.get()
}

fn state_mut(s: &mut Shell) -> &mut Canvases {
    s.get_mut()
}

fn editing(s: &Shell) -> bool {
    s.mode() == Mode::Write && state(s).base.is_some()
}

pub fn init(s: &mut Shell) {
    s.insert(Canvases::default());
}

fn fits(s: &Shell, target: &Target) -> Option<u8> {
    let entry = s.objects().entry(target.uuid()?)?;
    (entry.object_type == ObjectType::Canvas).then_some(10)
}

pub fn on_event(s: &mut Shell, event: &Event) {
    match event {
        Event::VaultClosing => {
            dialogs::put_away(s);
            s.insert(Canvases::default());
        }
        Event::Opened(target) => open(s, target),
        Event::ObjectsChanged => {
            state_mut(s).stale = true;
            read_notes(s);
        }
        Event::FilesChanged(uuids) => {
            let d = state_mut(s);
            if d.uuid.as_ref().is_some_and(|u| uuids.contains(u)) {
                d.stale = true;
            }
            if uuids.iter().any(|u| d.excerpts.contains_key(u)) {
                read_notes(s);
            }
        }
        Event::PrefixesChanged => read_prefixes(s),
        Event::ModeChanged(Mode::Read) => {
            dialogs::put_away(s);
            let d = state_mut(s);
            input::put_back(d);
            d.selected = Picked::default();
        }
        Event::CloseDialogs => dialogs::put_away(s),
        _ => {}
    }
}

fn open(s: &mut Shell, target: &Target) {
    dialogs::put_away(s);
    let uuid = target.uuid().filter(|_| fits(s, target).is_some());
    let uuid = uuid.map(str::to_owned);
    s.insert(Canvases {
        uuid,
        ..Canvases::default()
    });
    read(s);
    read_prefixes(s);
}

fn read(s: &mut Shell) {
    let Some(uuid) = state(s).uuid.clone() else {
        return;
    };
    state_mut(s).stale = false;
    let asked = uuid.clone();
    s.spawn_vault(
        Lane::Files,
        move |_, vault| canvas_read(&vault.ctx_for(&uuid), &uuid),
        move |s, saved, _| {
            let d = state_mut(s);
            if d.uuid.as_ref() != Some(&asked) {
                return;
            }
            let shown = d.base.as_ref().map(|base| base.version.clone());
            match saved {
                Ok(saved) if shown.as_ref() == Some(&saved.version) => {}
                // The person began to change it meanwhile.
                Ok(_) if !d.is_free() => d.stale = true,
                Ok(saved) => {
                    d.unreadable = None;
                    d.adopt(saved);
                    s.set_uneditable(false);
                    read_notes(s);
                }
                Err(e) if shown.is_none() => {
                    d.unreadable = Some(e);
                    s.set_uneditable(true);
                }
                // Gone or damaged: the next opening says why.
                Err(_) => {}
            }
        },
    );
}

/// Read the notes that have a card.
fn read_notes(s: &mut Shell) {
    let mut notes: Vec<(String, String)> = Vec::new();
    for card in &state(s).board.nodes {
        let entry = object_of(s, card.file.as_deref()).and_then(|uuid| s.objects().entry(&uuid));
        if let Some(entry) = entry.filter(|e| e.object_type == ObjectType::Note) {
            notes.push((entry.uuid.clone(), entry.title.clone()));
        }
    }
    if notes.is_empty() {
        return;
    }
    s.spawn_vault(
        Lane::Files,
        move |_, vault| {
            let start = |(uuid, title): (String, String)| {
                let text = page::page_read(&vault.ctx_for(&uuid), uuid.clone()).ok()?;
                Some((uuid, cards::excerpt(&text, &title)))
            };
            notes.into_iter().filter_map(start).collect()
        },
        |s, excerpts, _| state_mut(s).excerpts = excerpts,
    );
}

/// The object of this vault that a card's `file` names.
fn object_of(s: &Shell, file: Option<&str>) -> Option<String> {
    uri::object_uuid_in(file?, &s.vault()?.id)
}

fn read_prefixes(s: &mut Shell) {
    if state(s).uuid.is_none() {
        return;
    }
    s.spawn_vault(
        Lane::Files,
        |_, vault| index::prefixes(vault).unwrap_or_default(),
        |s, prefixes, _| state_mut(s).prefixes = prefixes,
    );
}

/// Send what changed. Whether something is not saved yet.
fn save(s: &mut Shell) -> bool {
    let held = s.saves_held();
    let d = state_mut(s);
    if d.saving {
        return true;
    }
    d.save_at = None;
    let ops = d.unsaved();
    let (Some(uuid), Some(base)) = (d.uuid.clone(), d.base.clone()) else {
        return false;
    };
    let sent = (base.version.clone(), ops);
    if sent.1.is_empty() && d.failed {
        // The person took back what could not be saved.
        d.is_well();
    }
    if sent.1.is_empty() || d.sent.as_ref() == Some(&sent) {
        return false;
    }
    if held {
        // The end of the hold wakes `tick`.
        d.save_at = Some(0.0);
        return true;
    }
    d.saving = true;
    d.sent = Some(sent);
    let mine = d.board.clone();
    let (edited, board) = (uuid.clone(), mine.clone());
    s.spawn_vault(
        Lane::Files,
        move |_, vault| {
            let ctx = vault.ctx_for(&edited);
            // Without an answer it would be "saving" for good.
            no_panic(|| store(&ctx, &edited, base, board))
        },
        move |s, saved, tx| saved_as(s, &uuid, &mine, saved, tx),
    );
    true
}

/// The canvas after a save, and what of the changes has no place in it.
type Saved = Result<(CanvasObject, Vec<String>), String>;

/// Write what makes `mine` out of `base`. If the file is newer than that, the
/// same changes are made to what it has now.
fn store(ctx: &CerboContext, uuid: &str, mut base: CanvasObject, mut mine: Canvas) -> Saved {
    let mut lost = Vec::new();
    loop {
        let ops = board::ops(&base.canvas, &mine);
        match canvas_edit(ctx, uuid, ops, Some(&base.version)) {
            Ok(made) => return Ok((made.canvas, lost)),
            // Each time somebody else wrote meanwhile, so it comes to an end.
            Err(why) if why.starts_with(STALE_VERSION) => {
                let theirs = canvas_read(ctx, uuid)?;
                let (board, gone) = board::rebased(&base.canvas, &mine, &theirs.canvas);
                lost.extend(gone);
                (base, mine) = (theirs, board);
            }
            Err(why) => return Err(why),
        }
    }
}

/// `mine` is the board that was to be saved.
fn saved_as(s: &mut Shell, uuid: &str, mine: &Canvas, saved: Saved, tx: &mut Tx) {
    if saved.is_ok() {
        s.written(tx);
    }
    let d = state_mut(s);
    if d.uuid.as_deref() != Some(uuid) {
        match saved {
            Ok((_, lost)) if lost.is_empty() => {}
            Ok((_, lost)) => s.fail(CHANGED_ELSEWHERE, lost.join("\n")),
            Err(why) => s.fail("Could not save the canvas", why),
        }
        return;
    }
    d.saving = false;
    match saved {
        Ok((saved, mut lost)) => {
            let is_newer = saved.canvas != *mine;
            lost.extend(d.go_on(mine, saved));
            let lost = lost.join("\n");
            if d.awaited && !lost.is_empty() {
                // Who leaves is stopped once, to see it.
                d.lost = Some(Lost::Part(lost));
            } else if !lost.is_empty() {
                s.fail(CHANGED_ELSEWHERE, lost);
            }
            if is_newer {
                read_notes(s);
            }
        }
        Err(why) => {
            let why = format!("Not saved: {why}");
            d.sent = None;
            d.lost = d.awaited.then(|| Lost::All(why.clone()));
            d.message = Some(why);
            d.failed = true;
        }
    }
}

/// Give up what could not be saved and show the saved canvas.
fn discard(s: &mut Shell) {
    let d = state_mut(s);
    if d.saving {
        return;
    }
    if let Some(saved) = d.base.clone() {
        d.adopt(saved);
    }
    d.is_well();
    (d.touched, d.save_at, d.lost) = (false, None, None);
    // The file may be newer.
    d.stale = true;
    read_notes(s);
}

pub fn flush(s: &mut Shell) -> Flush {
    let d = state_mut(s);
    if let Some(lost) = d.lost.take() {
        d.awaited = false;
        return Flush::Failed(match lost {
            Lost::All(why) => why,
            Lost::Part(what) => format!("{CHANGED_ELSEWHERE}.\n{what}"),
        });
    }
    let kept = dialogs::keep(s);
    let waits = save(s);
    state_mut(s).awaited = waits;
    match kept {
        _ if waits => Flush::Saving,
        // Whether to correct it or to give it up is up to the person.
        Err(why) => Flush::Failed(why),
        Ok(()) => Flush::Clean,
    }
}

/// Whoever still waits asks again in every poll, after this. If nobody did
/// since the last one, they gave up: what they were to see is told now, and
/// must not stop who leaves later. True when something was told.
fn tell_lost(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    let d = state_mut(s);
    if std::mem::take(&mut d.awaited) {
        if d.lost.is_some() {
            tx.wake_at(clock);
        }
        return false;
    }
    let Some(Lost::Part(what)) = d.lost.take() else {
        return false;
    };
    s.fail(CHANGED_ELSEWHERE, what);
    true
}

pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    let told = tell_lost(s, clock, tx);
    let d = state_mut(s);
    if d.gesture.is_some() && d.save_at.is_some() {
        // Not in the middle of a drag.
        d.touched = true;
    }
    if std::mem::take(&mut d.touched) {
        d.save_at = Some(clock + SAVE_AFTER);
        tx.wake_at(clock + SAVE_AFTER);
    }
    let due = d.save_at.is_some_and(|at| at <= clock);
    if due && !s.saves_held() {
        save(s);
    }
    if state(s).stale && state(s).is_free() {
        read(s);
    }
    told
}
