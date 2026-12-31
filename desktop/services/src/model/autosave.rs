//! A save that waits a moment for more typing, and is never lost: leaving the
//! page or scheduling a save of another page releases the one that waits.
//!
//! It only decides. The caller owns the timer and hands what is released to
//! `Services::queue_write`, which keeps saves in order and which
//! `Services::flush_writes` waits for.

use std::time::{Duration, Instant};

/// A text to save now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Save<K> {
    pub key: K,
    pub text: String,
}

pub struct Autosave<K> {
    delay: Duration,
    waiting: Option<Waiting<K>>,
}

struct Waiting<K> {
    save: Save<K>,
    /// The text differs from what is stored. One that does not is never
    /// written, so looking at a page leaves its files as they are.
    dirty: bool,
    due: Instant,
}

impl<K: PartialEq> Autosave<K> {
    pub fn new(delay: Duration) -> Self {
        Self { delay, waiting: None }
    }

    /// Save `text` after the delay, in place of what waits for the same key.
    /// Answers the save of another key that waited: do it now.
    #[must_use]
    pub fn schedule(&mut self, key: K, text: String, dirty: bool, now: Instant) -> Option<Save<K>> {
        let left = if self.waiting.as_ref().is_some_and(|w| w.save.key != key) { self.flush() } else { None };
        self.waiting = Some(Waiting { save: Save { key, text }, dirty, due: now + self.delay });
        left
    }

    /// When to call [`Self::due`] next.
    pub fn deadline(&self) -> Option<Instant> {
        self.waiting.as_ref().map(|w| w.due)
    }

    /// The save whose delay is over.
    #[must_use]
    pub fn due(&mut self, now: Instant) -> Option<Save<K>> {
        if self.deadline().is_some_and(|due| due <= now) { self.flush() } else { None }
    }

    /// The save that waits, without waiting longer.
    #[must_use]
    pub fn flush(&mut self) -> Option<Save<K>> {
        self.waiting.take().filter(|w| w.dirty).map(|w| w.save)
    }

    /// Drop the save that waits for `key`; whether there was one.
    pub fn cancel(&mut self, key: &K) -> bool {
        self.waiting.take_if(|w| w.save.key == *key).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELAY: Duration = Duration::from_millis(800);

    fn save(key: &'static str, text: &str) -> Option<Save<&'static str>> {
        Some(Save { key, text: text.into() })
    }

    #[test]
    fn saves_once_after_the_delay_with_the_latest_text() {
        let (mut autosave, start) = (Autosave::new(DELAY), Instant::now());
        assert_eq!(autosave.schedule("a", "one".into(), true, start), None);
        let later = start + Duration::from_millis(137);
        assert_eq!(autosave.schedule("a", "two".into(), true, later), None);
        assert_eq!(autosave.deadline(), Some(later + DELAY));
        assert_eq!(autosave.due(start + DELAY), None);
        assert_eq!(autosave.due(later + DELAY), save("a", "two"));
        assert_eq!(autosave.due(later + DELAY * 10), None);
        assert_eq!(autosave.deadline(), None);
    }

    #[test]
    fn saves_the_page_being_left_when_another_is_scheduled() {
        let (mut autosave, now) = (Autosave::new(DELAY), Instant::now());
        assert_eq!(autosave.schedule("a", "edited".into(), true, now), None);
        assert_eq!(autosave.schedule("b", "loaded".into(), false, now), save("a", "edited"));
        assert_eq!(autosave.due(now + DELAY), None);
    }

    #[test]
    fn never_writes_a_page_that_was_only_opened() {
        let (mut autosave, now) = (Autosave::new(DELAY), Instant::now());
        assert_eq!(autosave.schedule("a", "loaded".into(), false, now), None);
        assert_eq!(autosave.schedule("b", "loaded too".into(), false, now), None);
        assert_eq!(autosave.flush(), None);
        assert_eq!(autosave.due(now + DELAY * 10), None);
    }

    #[test]
    fn flush_releases_the_save_at_once_and_only_once() {
        let (mut autosave, now) = (Autosave::new(DELAY), Instant::now());
        assert_eq!(autosave.schedule("a", "edited".into(), true, now), None);
        assert_eq!(autosave.flush(), save("a", "edited"));
        assert_eq!(autosave.due(now + DELAY), None);
    }

    #[test]
    fn cancel_leaves_a_save_of_another_key() {
        let (mut autosave, now) = (Autosave::new(DELAY), Instant::now());
        assert_eq!(autosave.schedule("a", "edited".into(), true, now), None);
        assert!(!autosave.cancel(&"b"));
        assert!(autosave.cancel(&"a"));
        assert_eq!(autosave.flush(), None);
    }
}
