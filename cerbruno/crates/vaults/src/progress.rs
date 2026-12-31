//! How far a clone or an import is, on its way from a thread to the window.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cerbo_core::git::{CloneProgress, CloneStage};
use cerbruno_shell::Backend;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Holds the news nobody has looked at yet, only the newest.
pub(crate) struct Feed<T>(Arc<Mutex<Option<T>>>);

impl<T> Clone for Feed<T> {
    fn clone(&self) -> Feed<T> {
        Feed(self.0.clone())
    }
}

impl<T> Default for Feed<T> {
    fn default() -> Feed<T> {
        Feed(Arc::default())
    }
}

impl<T> Feed<T> {
    pub fn send(&self, news: T, b: &Backend) {
        *lock(&self.0) = Some(news);
        b.wake();
    }

    pub fn take(&self) -> Option<T> {
        lock(&self.0).take()
    }
}

/// The shortest time between two updates of one stage.
const INTERVAL: Duration = Duration::from_millis(100);

/// Milliseconds to wait after the first update of each stage, so a test sees
/// every stage of a local clone. The old app knows the same variable.
const TEST_DELAY: &str = "CERBO_TEST_CLONE_PROGRESS_DELAY_MS";

/// Lets through one update per interval, but always the first of a stage, the
/// last of the stage before it and, with [`Throttle::flush`], the last of all.
pub(crate) struct Throttle<F: Fn(CloneProgress)> {
    send: F,
    delay: Duration,
    state: Mutex<Throttled>,
}

#[derive(Default)]
struct Throttled {
    sent: Option<Instant>,
    stage: Option<CloneStage>,
    held: Option<CloneProgress>,
}

impl<F: Fn(CloneProgress)> Throttle<F> {
    pub fn new(send: F) -> Throttle<F> {
        let delay = std::env::var(TEST_DELAY).ok();
        let delay = delay.and_then(|ms| ms.parse().ok());
        Throttle {
            send,
            delay: Duration::from_millis(delay.unwrap_or_default()),
            state: Mutex::default(),
        }
    }

    /// An update that came at `now`.
    pub fn offer(&self, progress: CloneProgress, now: Instant) {
        let mut state = lock(&self.state);
        let starts = state.stage != Some(progress.stage);
        let due = state.sent.is_none_or(|sent| now - sent >= INTERVAL);
        if !starts && !due {
            state.held = Some(progress);
            return;
        }
        if let Some(held) = state.held.take().filter(|_| starts) {
            (self.send)(held);
        }
        state.stage = Some(progress.stage);
        state.sent = Some(now);
        (self.send)(progress);
        if starts {
            std::thread::sleep(self.delay);
        }
    }

    /// The clone has ended.
    pub fn flush(&self) {
        let held = lock(&self.state).held.take();
        if let Some(held) = held {
            (self.send)(held);
        }
    }
}

/// What to show when `next` comes: within a stage it never goes back.
pub(crate) fn merge(shown: Option<CloneProgress>, next: CloneProgress) -> CloneProgress {
    match shown {
        Some(shown)
            if shown.stage == next.stage && shown.total == next.total && next.done < shown.done =>
        {
            CloneProgress {
                bytes: shown.bytes.max(next.bytes),
                ..shown
            }
        }
        _ => next,
    }
}

pub(crate) fn stage_label(stage: CloneStage) -> &'static str {
    match stage {
        CloneStage::Connecting => "Connecting…",
        CloneStage::Receiving => "Receiving…",
        CloneStage::Resolving => "Resolving…",
        CloneStage::CheckingOut => "Checking out…",
        CloneStage::Downloading => "Downloading attachments…",
        CloneStage::Registering => "Registering the vault…",
    }
}

/// From 0 to 1, or `None` while the total is not known.
pub(crate) fn fraction(p: &CloneProgress) -> Option<f32> {
    let total = p.total.filter(|t| *t > 0)?;
    Some((p.done.min(total) as f64 / total as f64) as f32)
}

/// `137 / 1370 objects · 1.3 KiB`, as far as it is known.
pub(crate) fn counts(p: &CloneProgress) -> String {
    let unit = match p.stage {
        CloneStage::Receiving => " objects",
        CloneStage::Resolving => " deltas",
        CloneStage::CheckingOut => " files",
        _ => "",
    };
    let of = p.total.filter(|t| *t > 0);
    let of = of.map(|total| format!("{} / {total}{unit}", p.done.min(total)));
    let bytes = p.bytes.filter(|b| *b > 0).map(kib);
    let parts: Vec<_> = of.into_iter().chain(bytes).collect();
    parts.join(" · ")
}

fn kib(bytes: u64) -> String {
    let mut value = bytes as f64;
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut unit = "";
    for next in ["KiB", "MiB", "GiB", "TiB"] {
        if !unit.is_empty() && value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    format!("{value:.1} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(stage: CloneStage, done: u64) -> CloneProgress {
        CloneProgress {
            stage,
            done,
            total: Some(1370),
            bytes: None,
        }
    }

    #[test]
    fn each_stage_starts_and_ends_and_the_rest_is_held_back() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let throttle = {
            let sent = sent.clone();
            Throttle::new(move |p: CloneProgress| lock(&sent).push((p.stage, p.done)))
        };
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        throttle.offer(CloneProgress::stage(CloneStage::Connecting), ms(0));
        throttle.offer(at(CloneStage::Receiving, 1), ms(10));
        throttle.offer(at(CloneStage::Receiving, 137), ms(50));
        throttle.offer(at(CloneStage::Receiving, 500), ms(90));
        throttle.offer(at(CloneStage::Receiving, 900), ms(110));
        throttle.offer(at(CloneStage::Receiving, 1370), ms(120));
        throttle.offer(at(CloneStage::CheckingOut, 1), ms(130));
        throttle.offer(at(CloneStage::CheckingOut, 2), ms(140));
        throttle.flush();
        throttle.flush();
        assert_eq!(
            *lock(&sent),
            [
                (CloneStage::Connecting, 0),
                (CloneStage::Receiving, 1),
                (CloneStage::Receiving, 900),
                (CloneStage::Receiving, 1370),
                (CloneStage::CheckingOut, 1),
                (CloneStage::CheckingOut, 2),
            ]
        );
    }

    #[test]
    fn progress_never_goes_back_within_a_stage() {
        let shown = Some(at(CloneStage::Receiving, 900));
        let late = CloneProgress {
            bytes: Some(137),
            ..at(CloneStage::Receiving, 137)
        };
        let merged = merge(shown.clone(), late);
        assert_eq!((merged.done, merged.bytes), (900, Some(137)));
        let next = merge(shown, at(CloneStage::Resolving, 1));
        assert_eq!((next.stage, next.done), (CloneStage::Resolving, 1));
    }

    #[test]
    fn counts_say_what_is_counted() {
        let receiving = CloneProgress {
            bytes: Some(1370),
            ..at(CloneStage::Receiving, 137)
        };
        assert_eq!(counts(&receiving), "137 / 1370 objects · 1.3 KiB");
        assert_eq!(counts(&at(CloneStage::Resolving, 137)), "137 / 1370 deltas");
        assert_eq!(
            counts(&at(CloneStage::CheckingOut, 137)),
            "137 / 1370 files"
        );
        assert_eq!(counts(&at(CloneStage::Downloading, 137)), "137 / 1370");
        let connecting = CloneProgress::stage(CloneStage::Connecting);
        assert_eq!(
            (counts(&connecting), fraction(&connecting)),
            (String::new(), None)
        );
        assert_eq!(kib(137), "137 B");
        assert_eq!(kib(137 << 20), "137.0 MiB");
    }
}
