# Design: cerbo-rune for Android

## Context

Rune has an Android host of its own: the Kotlin class `dev.rune.RuneActivity` loads a `cdylib` named in the manifest and calls its entry. Its CLI (`rune android build`) compiles the library, the Kotlin sources and the manifest into a signed APK with the tools of the Android SDK. The Tauri app runs `cerboid` on a thread (`src-tauri/src/android.rs`).

## Decisions

### D1. A crate of its own

`crates/android` is the only `cdylib`, so desktop builds link nothing more. Its dependencies are for `target_os = "android"` only; on other systems it is empty. A `cdylib` target in the `cerbruno` package would be built with every desktop build.

### D2. The daemon on a thread

The crate calls `cerboid::spawn` before it links the backend to the daemon, and keeps the daemon as long as the process. The client still talks to it through the socket, so `DaemonLink` does not change. Android may run the entry again in a process that lives on; the daemon and the environment are set up once.

### D3. Folders through the XDG variables

`HOME` and the `XDG_*` variables point into the app's storage before any thread of the app starts, as in the Tauri app. `cerbo-core` needs no Android code.

### D4. `Start::mobile` instead of `cfg`

What the client hides or does differently is decided by a value the entry sets, not by the target. So the tests on Linux run the whole phone path. `cfg` is left to what does not compile or exist: notifications over D-Bus, `/proc/locks`, SSH remotes.

### D5. Files as handles

Android gives a `content://` handle, not a path. The picker copies the file into the cache of the app and passes the path on, so that attaching stays the same code. The copies are deleted before the next pick, and the system may clear the cache at any time.

### D6. Opening a file in another app

Rune refuses `open_path` on Android, and offers the share sheet, which covers sending a file to a viewer. An "open with" sheet needs Kotlin code of our own; the share sheet is enough for now.

### D7. SSH is off

As for the Tauri app: `cerbo-core/ssh` is enabled by a target-specific dependency for every system but Android.

### D8. Words the keyboard has not finished

An Android keyboard keeps a word to itself until the space after it. Rune draws that word, but puts only finished words in the text of a field and calls the handlers of the field only for them. Turning autocorrection off does not change this: Gboard goes on. An input type that stops it (that of a visible password) would also stop Chinese input and typing by gliding.

So whatever reads a field while the person types reads it with the unfinished word (`TextEdit::text_with_preedit`): the buttons, the filters, the search. What a handler did for the finished text, the tick of the plugin does for the unfinished word: the search, the list of links in the text, the folders in "Move to…", the name that follows the address of a clone. A choice from a list finishes the word first.

Before the app saves on the way to the background it finishes the word itself, because Rune would do it only in the next frame. One-line fields (names, addresses, search) turn autocorrection off, so that no name is changed.

### D9. Faults of the chat that the tests showed

Two tests failed now and then under load, and both had found a fault that every platform has. After the answer to a question of the agent the feed could leave its end, so the next question was below the screen: the tab now goes back to the end, unless the person had scrolled away. And a message to a session that had ended could come back with "the session ended" although the session was resumed, because older news came late: the tab now asks the daemon before it gives the message back.

## Risks

- [Android kills an app in the background without a word] The text is saved when the app loses the focus.
- [RocksDB, OpenSSL and libgit2 are compiled from source] The first build takes long; later ones reuse `target`.
- [A debug key signs the APK by default] A release needs a key that stays the same, or an update cannot be installed over it. The script takes one from the environment.
