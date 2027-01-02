//! The frame every feature plugs into: the root state [`Shell`], the text of
//! the open page, and the contract of a [`Plugin`]. Features know this crate
//! and never each other (design of `port-desktop-features-to-cerbruno`,
//! section 3).

mod ahead;
mod app;
mod commands;
mod dialogs;
mod doc;
mod event;
mod files;
mod frame;
mod header;
pub mod icons;
mod keys;
mod layout;
mod nav;
mod objects;
mod plugin;
mod services;
mod shell;
mod talk;
mod target;
mod theme;
mod toolbar;
pub mod widgets;
mod window;

pub use ahead::TypingHold;
pub use app::app;
pub use cerbruno_backend::{Backend, Lane, LinkStatus, Saved, VaultSession};
pub use doc::{Doc, DocState};
pub use event::{AgentFacts, ChatItem, Event, Facts, GitFacts, Heading, Picture, Temporary};
pub use header::object_header;
pub use keys::Chord;
pub use layout::{Side, Width};
pub use objects::Objects;
pub use plugin::{
    Act, Action, Badge, BadgeKind, DotColor, Flush, Overlay, Part, Place, Plugin, Tab, ToolbarSpot,
    View, Viewer,
};
pub use services::{
    DiffSpec, MarkdownSpec, QuitCheck, Services, SignInAnswer, SignInAsk, SignInDone,
    SignInPurpose, SignInQuestion,
};
pub use shell::{SaveHold, Shell, Start, VaultChoice};
pub use talk::{Confirm, Toast, ToastKind};
pub use target::{DiffSource, How, Mode, Target};
pub use theme::{Colors, ContextColors, TemporaryColors, Theme};
pub use toolbar::toolbar_height;
pub use widgets::{message, selectable};

/// Pictures decoded once and shared by every feature.
pub type Images = rune::ImageCache;
