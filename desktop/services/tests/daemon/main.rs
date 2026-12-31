//! `Services` against a real `cerboid` built from this tree, with its scripted
//! agent and with repositories on this disk. Every daemon has directories of
//! its own; nothing of the person who runs the tests is read or written.

mod agents;
mod connection;
mod git;
mod remotes;
mod support;
