//! Git works on files, so what the person typed must be in them first.

use std::cell::Cell;
use std::rc::Rc;

use cerbruno_shell::Shell;
use rune::Tx;

/// Why nothing was done.
pub const FAILED: &str = "Not everything is saved, so nothing was done.";

/// Save everything, then tell `then` whether it worked. The person learns the
/// reason from the shell.
pub fn save_then(
    s: &mut Shell,
    then: impl FnOnce(&mut Shell, bool, &mut Tx) + 'static,
    tx: &mut Tx,
) {
    // The shell takes one closure for each outcome and calls one of them.
    let then = Rc::new(Cell::new(Some(then)));
    let tell = |saved: bool| {
        let then = then.clone();
        move |s: &mut Shell, tx: &mut Tx| {
            if let Some(then) = then.take() {
                then(s, saved, tx);
            }
        }
    };
    s.after_flush_or(tell(true), tell(false), tx);
}
