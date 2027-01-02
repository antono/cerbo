//! Following a link of a rendered text.

use cerbo_core::uri;
use cerbruno_shell::{Event, How, Lane, Shell, Target};
use rune::Tx;

use crate::address::Address;
use crate::known::known;
use crate::preview;

/// Go where `href` leads. `from` is the object whose text it is in.
pub fn follow(s: &mut Shell, href: &str, from: Option<&str>, tx: &mut Tx) {
    let object = |uuid| Target::Object {
        uuid,
        at: uri::parse_object(href).and_then(|o| o.fragment),
    };
    match known(s).address(href) {
        Address::Object(uuid) => s.open(object(uuid), How::Push, tx),
        Address::Foreign { vault, uuid } => s.open_vault(vault, Some(object(uuid)), tx),
        Address::Asset(name) => open_asset(s, name, from),
        // A heading of another text than the page is nowhere to go to.
        Address::Heading(heading) if from.is_some() && from == s.target().uuid() => {
            preview::show_anchor(s, &heading, tx);
        }
        Address::Outside(address) => open_outside(s, address, tx),
        Address::Heading(_) | Address::Nothing => {}
    }
}

/// `assets/scan.pdf`: the attachment of that name, or the file in the page's
/// own folder, where old versions of Cerbo kept them.
fn open_asset(s: &mut Shell, name: String, from: Option<&str>) {
    let known = known(s).clone();
    let file = match known.attachment_named(&name) {
        Some(attachment) if attachment.not_downloaded => {
            let why = format!("{name} is not downloaded: {}", crate::known::ON_THE_SERVER);
            return s.fail("Could not open the file", why);
        }
        Some(attachment) => Some(attachment.path.clone()),
        None => from.and_then(|from| known.asset(from, &name)),
    };
    s.spawn(
        Lane::Files,
        move |_| file.filter(|f| f.is_file()),
        move |s, file, tx| {
            const WHAT: &str = "Could not open the file";
            match file {
                Some(file) => s.open_file(file, WHAT, tx),
                None => s.fail(WHAT, format!("This page has no file {name}.")),
            }
        },
    );
}

fn open_outside(s: &mut Shell, address: String, tx: &mut Tx) {
    const WHAT: &str = "Could not open the link";
    let telegram = address
        .get(..3)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("tg:"));
    if telegram && s.is_mobile() {
        return s.fail(WHAT, "tg: links do not open on a phone yet.");
    }
    if telegram {
        // Rune refuses the scheme, so ask the system directly.
        return s.spawn(
            Lane::Free,
            move |_| std::process::Command::new("xdg-open").arg(address).status(),
            |s, opened, _| match opened {
                Ok(status) if status.success() => {}
                Ok(_) => s.fail(WHAT, "No program opens tg: links."),
                Err(e) => s.fail(WHAT, e),
            },
        );
    }
    if let Err(e) = tx.open_url(&address) {
        s.fail(WHAT, e);
    }
}

pub fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    if let Event::OpenLink { href, from } = event {
        follow(s, href, from.as_deref(), tx);
    }
}
