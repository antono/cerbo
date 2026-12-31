use std::cell::Cell;
use std::rc::Rc;

/// Counts vault switches. An answer to a question asked before a switch
/// belongs to a vault that is no longer open.
#[derive(Clone, Default)]
pub struct VaultEpoch(Rc<Cell<u64>>);

/// The vault as it was when a question was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp(u64);

impl VaultEpoch {
    pub fn stamp(&self) -> Stamp {
        Stamp(self.0.get())
    }

    pub fn is_current(&self, stamp: Stamp) -> bool {
        self.stamp() == stamp
    }

    /// The app, on every vault switch.
    pub fn advance(&self) {
        self.0.set(self.0.get() + 1);
    }
}
