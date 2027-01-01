//! What the links of a page lead to, and how that looks.

use std::collections::BTreeMap;

use cerbo_core::uri;
use cerbruno_backend::{Lane, index};
use cerbruno_shell::{Colors, Shell};
use rune::{Color, DecorationStyle};
use rune_kit::Kit;

use crate::Write;
use crate::preview::Aim;

/// What a link leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// The web, a file, another vault.
    Outside,
    /// An object of this vault.
    Object(String),
    /// An object that is not in the vault.
    Broken,
    /// A mention with a prefix the vault knows, and one with another.
    Mention,
    UnknownMention,
}

impl State {
    pub fn color(&self, k: &Kit) -> Option<Color> {
        Some(match self {
            State::Outside => k.ext::<Colors>().link,
            State::Object(_) => k.c.bg_accent,
            State::Broken => Color::srgb(0xdc2626),
            State::Mention | State::UnknownMention => return None,
        })
    }

    pub fn underline(&self, k: &Kit) -> Option<(Color, DecorationStyle)> {
        Some(match self {
            State::Outside => return None,
            State::Object(_) => (k.c.bg_accent, DecorationStyle::Solid),
            State::Broken => (Color::srgb(0xdc2626), DecorationStyle::Dashed),
            State::Mention => (k.c.bg_accent, DecorationStyle::Dotted),
            State::UnknownMention => (Color::srgb(0xb45309), DecorationStyle::Dashed),
        })
    }
}

/// The prefixes of the open vault and what they stand for.
pub type Prefixes = BTreeMap<String, String>;

pub fn state(s: &Shell, prefixes: &Prefixes, aim: &Aim) -> State {
    match aim {
        Aim::Href(href) => {
            let vault = s.vault().map_or("", |v| v.id.as_str());
            match uri::object_uuid_in(href, vault) {
                Some(uuid) if s.objects().entry(&uuid).is_some() => State::Object(uuid),
                Some(_) => State::Broken,
                None => State::Outside,
            }
        }
        Aim::Mention(prefix) if prefixes.contains_key(prefix) => State::Mention,
        Aim::Mention(_) => State::UnknownMention,
    }
}

/// Read the prefixes of the vault again.
pub fn load_prefixes(s: &mut Shell) {
    s.spawn_vault(
        Lane::Files,
        |_, vault| index::prefixes(vault),
        |s, prefixes, _| {
            // Without them the mentions look unknown, which is what they are.
            let prefixes = prefixes.unwrap_or_default();
            let write = s.get_mut::<Write>();
            if write.prefixes != prefixes {
                write.prefixes = prefixes;
                write.sheet.get_mut().repaint();
            }
        },
    );
}

/// The address the shell opens for `aim`, when it leads somewhere.
pub fn href(s: &Shell, aim: &Aim) -> Option<String> {
    let state = state(s, &s.get::<Write>().prefixes, aim);
    match (state, aim) {
        (State::Object(uuid), _) => Some(uri::local(&uuid)),
        (State::Outside, Aim::Href(href)) => Some(href.clone()),
        _ => None,
    }
}
