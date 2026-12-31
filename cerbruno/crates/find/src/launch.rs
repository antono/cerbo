//! A `cerbo:` link the program was started with.

use cerbo_core::uri;
use cerbruno_shell::{Lane, Shell, Target};
use rune::Tx;

/// Open the object `href` names, in its vault. What goes wrong is shown.
pub fn open_link(s: &mut Shell, href: &str, tx: &mut Tx) {
    let Some(link) = uri::parse_object(href) else {
        s.fail(
            "Could not open the link",
            format!("Cerbo cannot open the link {href}: it names no object of a vault."),
        );
        return;
    };
    let target = Target::Object {
        uuid: link.uuid,
        at: link.fragment,
    };
    s.open_linked(link.vault.as_deref(), target, tx);
}

/// [`open_link`] for a link the program was started with: call it right after
/// [`Shell::new`]. It waits for the vault that is being opened, so that a link
/// without a vault finds one.
pub fn open_at_start(s: &mut Shell, href: String) {
    // The vault is read on this lane too, before this.
    s.spawn(
        Lane::Files,
        |_| (),
        move |s, (), tx| open_link(s, &href, tx),
    );
}
