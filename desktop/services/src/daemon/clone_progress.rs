//! Clone progress for the window, throttled: at most one update per
//! [`INTERVAL`], but always the first of a stage, the last of the stage before
//! it and, on [`Throttle::flush`], the very last one.

use cerbo_core::git::{CloneProgress, CloneStage};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The shortest time between two updates the window gets.
const INTERVAL: Duration = Duration::from_millis(100);

/// Milliseconds to sleep after the first update of each stage, so an e2e
/// test can see every stage of a local clone that would otherwise end at
/// once.
const TEST_DELAY_ENV: &str = "CERBO_TEST_CLONE_PROGRESS_DELAY_MS";

fn test_delay() -> Duration {
    std::env::var(TEST_DELAY_ENV)
        .ok()
        .and_then(|ms| ms.trim().parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or_default()
}

#[derive(Default)]
struct State {
    last_sent: Option<Instant>,
    stage: Option<CloneStage>,
    /// The newest update held back by the interval.
    pending: Option<CloneProgress>,
}

pub(super) struct Throttle<F: Fn(CloneProgress)> {
    send: F,
    interval: Duration,
    delay: Duration,
    state: Mutex<State>,
}

impl<F: Fn(CloneProgress)> Throttle<F> {
    /// A throttle with [`INTERVAL`] and the test delay from the environment.
    pub fn new(send: F) -> Throttle<F> {
        Throttle::with(send, INTERVAL, test_delay())
    }

    fn with(send: F, interval: Duration, delay: Duration) -> Throttle<F> {
        Throttle { send, interval, delay, state: Mutex::default() }
    }

    /// Take an update that happened at `now`.
    pub fn offer(&self, progress: CloneProgress, now: Instant) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let new_stage = state.stage != Some(progress.stage);
        let due = state.last_sent.is_none_or(|last| now.duration_since(last) >= self.interval);
        if !new_stage && !due {
            state.pending = Some(progress);
            return;
        }
        // On a new stage, the end of the stage before, so its bar is seen full.
        if let Some(pending) = state.pending.take().filter(|_| new_stage) {
            (self.send)(pending);
        }
        state.stage = Some(progress.stage);
        state.last_sent = Some(now);
        (self.send)(progress);
        if new_stage && !self.delay.is_zero() {
            std::thread::sleep(self.delay);
        }
    }

    /// Send the update held back, if any: the clone has ended.
    pub fn flush(&self) {
        let pending = self.state.lock().unwrap_or_else(|e| e.into_inner()).pending.take();
        if let Some(pending) = pending {
            (self.send)(pending);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn at(stage: CloneStage, done: u64) -> CloneProgress {
        CloneProgress { stage, done, total: Some(1370), bytes: None }
    }

    #[test]
    fn sends_at_most_one_per_interval_and_every_stage_change() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let throttle = {
            let sent = sent.clone();
            Throttle::with(
                move |p: CloneProgress| sent.lock().unwrap().push((p.stage, p.done)),
                INTERVAL,
                Duration::ZERO,
            )
        };
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        throttle.offer(CloneProgress::stage(CloneStage::Connecting), ms(0));
        throttle.offer(at(CloneStage::Receiving, 1), ms(10)); // new stage: sent
        throttle.offer(at(CloneStage::Receiving, 137), ms(50)); // held
        throttle.offer(at(CloneStage::Receiving, 500), ms(90)); // held, replaces 137
        throttle.offer(at(CloneStage::Receiving, 900), ms(110)); // due: sent
        throttle.offer(at(CloneStage::Receiving, 1370), ms(120)); // held
        throttle.offer(at(CloneStage::CheckingOut, 1), ms(130)); // flushes 1370, then sent
        throttle.offer(at(CloneStage::CheckingOut, 2), ms(140)); // held
        throttle.flush();
        throttle.flush(); // nothing left
        assert_eq!(
            *sent.lock().unwrap(),
            vec![
                (CloneStage::Connecting, 0),
                (CloneStage::Receiving, 1),
                (CloneStage::Receiving, 900),
                (CloneStage::Receiving, 1370),
                (CloneStage::CheckingOut, 1),
                (CloneStage::CheckingOut, 2),
            ]
        );
    }
}
