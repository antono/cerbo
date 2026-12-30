//! `cerbruno`: a native desktop UI for Cerbo vaults, drawn with Rune (spec
//! `native-desktop-ui`). Only [`app`] knows the toolkit; the other modules
//! would serve another one unchanged.

pub mod app;
pub mod preview;
pub mod vault;
pub mod worker;
