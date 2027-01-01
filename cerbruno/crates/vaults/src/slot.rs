//! One place for each dialog of this crate: its state is there while it is open.

use cerbruno_shell::Shell;
use rune::Tx;

struct Slot<T>(Option<T>);

/// Call it once for each kind of dialog, before anything else here.
pub(crate) fn add<T: 'static>(s: &mut Shell) {
    s.insert(Slot::<T>(None));
}

/// Open this dialog instead of the one that is open, unless that one cannot
/// be left now.
pub(crate) fn show<T: 'static>(s: &mut Shell, state: T, tx: &mut Tx) {
    if free(s, tx) {
        s.insert(Slot(Some(state)));
        s.modal(true);
    }
}

/// Close every dialog. False when one stays, such as a running clone.
pub(crate) fn free(s: &mut Shell, tx: &mut Tx) -> bool {
    s.close_dialogs(tx);
    !s.dialog_open()
}

/// Close it, if it is open.
pub(crate) fn hide<T: 'static>(s: &mut Shell) {
    if s.get_mut::<Slot<T>>().0.take().is_some() {
        s.modal(false);
    }
}

pub(crate) fn get<T: 'static>(s: &Shell) -> Option<&T> {
    s.get::<Slot<T>>().0.as_ref()
}

pub(crate) fn get_mut<T: 'static>(s: &mut Shell) -> Option<&mut T> {
    s.get_mut::<Slot<T>>().0.as_mut()
}
