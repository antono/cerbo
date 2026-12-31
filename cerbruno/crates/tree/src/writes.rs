//! What the sidebar writes into the vault. It waits while git works on the same
//! files, and nobody leaves the vault or the app before it is done.

use std::collections::VecDeque;
use std::sync::Arc;

use cerbruno_backend::no_panic;
use cerbruno_shell::{Backend, Flush, Lane, Shell, VaultSession};
use rune::Tx;

type Start = Box<dyn FnOnce(&mut Shell)>;

#[derive(Default)]
pub struct Writes {
    /// Starts when saves may run again.
    waiting: VecDeque<Start>,
    /// Every write that runs has a copy.
    running: Arc<()>,
    /// Somebody waited for the writes since the last poll, to leave the page
    /// or the app.
    awaited: bool,
    /// Why a write failed that somebody waited for.
    failed: Option<String>,
}

impl Writes {
    fn is_idle(&self) -> bool {
        self.waiting.is_empty() && Arc::strong_count(&self.running) == 1
    }
}

pub fn is_idle(s: &Shell) -> bool {
    s.get::<Writes>().is_idle()
}

/// Change files of the open vault, after all changes before this one. The
/// objects are read again afterwards.
pub fn write<T: Send + 'static>(
    s: &mut Shell,
    work: impl FnOnce(&VaultSession) -> Result<T, String> + Send + 'static,
    done: impl FnOnce(&mut Shell, Result<T, String>, &mut Tx) + Send + 'static,
) {
    start(s, move |s| {
        let done = ending(s, done);
        // Who waits for the answer, such as a dialog, gets one after a panic too.
        let work = move |_: &Backend, vault: &VaultSession| no_panic(|| work(vault));
        s.spawn_vault(Lane::Files, work, done);
    });
}

/// Run `start` now, or as soon as git is done with the files.
pub fn start(s: &mut Shell, start: impl FnOnce(&mut Shell) + 'static) {
    let waiting = &mut s.get_mut::<Writes>().waiting;
    waiting.push_back(Box::new(start));
    send_waiting(s);
}

/// The end of a write that starts now: it counts as running until this is
/// called or dropped.
pub fn ending<T, D>(
    s: &Shell,
    done: D,
) -> impl FnOnce(&mut Shell, Result<T, String>, &mut Tx) + Send + 'static + use<T, D>
where
    T: 'static,
    D: FnOnce(&mut Shell, Result<T, String>, &mut Tx) + Send + 'static,
{
    let running = s.get::<Writes>().running.clone();
    move |s: &mut Shell, result: Result<T, String>, tx: &mut Tx| {
        drop(running);
        let writes = s.get_mut::<Writes>();
        if let Err(e) = &result
            && writes.awaited
        {
            writes.failed = Some(e.clone());
        }
        done(s, result, tx);
        // Also after a failure: a part of it may be done.
        s.reload_objects();
        s.written(tx);
    }
}

/// Whoever still waits asks again in every poll, after this. A failure that
/// nobody asked for by the next poll must not stop who leaves later: they gave
/// up, and the write itself told the person.
pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) {
    send_waiting(s);
    let writes = s.get_mut::<Writes>();
    if !std::mem::take(&mut writes.awaited) {
        writes.failed = None;
    } else if writes.failed.is_some() {
        tx.wake_at(clock);
    }
}

/// A write can hold the saves itself, so each looks again.
fn send_waiting(s: &mut Shell) {
    while !s.saves_held()
        && let Some(start) = s.get_mut::<Writes>().waiting.pop_front()
    {
        start(s);
    }
}

pub fn flush(s: &mut Shell, _: &mut Tx) -> Flush {
    send_waiting(s);
    let writes = s.get_mut::<Writes>();
    writes.awaited = !writes.is_idle();
    match writes.failed.take() {
        Some(why) => Flush::Failed(why),
        None if writes.awaited => Flush::Saving,
        None => Flush::Clean,
    }
}
