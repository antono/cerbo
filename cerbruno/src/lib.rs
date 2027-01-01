//! The features of cerbruno. The program and the whole-app tests use the same
//! list.

use cerbruno_shell::Plugin;

pub static PLUGINS: &[&Plugin] = &[
    &cerbruno_tree::PLUGIN,
    &cerbruno_write::PLUGIN,
    &cerbruno_read::PLUGIN,
    &cerbruno_find::PLUGIN,
    &cerbruno_vaults::PLUGIN,
    &cerbruno_data::PLUGIN,
    &cerbruno_agent::PLUGIN,
    &cerbruno_git::PLUGIN,
];
