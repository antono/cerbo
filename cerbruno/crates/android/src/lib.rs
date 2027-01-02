//! `cerbo-rune` as an Android app. `dev.rune.RuneActivity` loads this library
//! and calls `start`. On other systems it is empty.
//!
//! Build it with `cerbruno/android.sh`.

#[cfg(target_os = "android")]
mod app;

#[cfg(target_os = "android")]
rune::android_main!(app::start);
