//! The start of the app: what `src/main.rs` is on a desktop.

use std::path::Path;
use std::sync::OnceLock;

use cerbo_core::context::CoreContext;
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::git::tls;
use cerbruno_shell::{Backend, Shell, Start, app};

/// The daemon of this process, which lives as long as the process does.
/// `None` inside when it did not start.
static DAEMON: OnceLock<Option<cerboid::Running>> = OnceLock::new();

/// Android calls it again when the person comes back to an app whose window
/// is gone but whose process is not.
pub fn start() {
    let dirs = DAEMON.get().is_none().then(use_app_storage);
    if let Some(Err(e)) = dirs {
        eprintln!("cerbo-rune: {e}");
        return;
    }
    let dirs = match CoreContext::new() {
        Ok(dirs) => dirs,
        Err(e) => return eprintln!("cerbo-rune: {e}"),
    };
    DAEMON.get_or_init(|| {
        use_system_certificates();
        start_daemon(dirs.clone())
    });
    let backend = Backend::start(dirs.into());
    backend.daemon().start();
    let start = Start {
        mobile: true,
        ..Start::default()
    };
    app(Shell::new(backend, cerbruno::PLUGINS, start)).run();
}

/// An app has no home folder and no XDG variables, by which `cerbo-core` finds
/// its folders: point them into the storage of the app.
fn use_app_storage() -> Result<(), String> {
    let files = rune::android::files_dir().ok_or("Android gave no folder for files")?;
    let cache = rune::android::cache_dir().ok_or("Android gave no folder for the cache")?;
    // SAFETY: no thread of ours runs yet, and those of Java do not read the
    // environment of C.
    unsafe {
        std::env::set_var("HOME", &files);
        std::env::set_var("XDG_CONFIG_HOME", files.join("config"));
        std::env::set_var("XDG_DATA_HOME", files.join("data"));
        std::env::set_var("XDG_STATE_HOME", files.join("state"));
        std::env::set_var("XDG_CACHE_HOME", &cache);
        // Android has no /tmp.
        std::env::set_var("TMPDIR", &cache);
    }
    let vm = rune::android::java_vm().ok_or("Android gave no Java machine")?;
    let context = rune::android::application_context().ok_or("Android gave no context")?;
    // SAFETY: Rune keeps both for the life of the process, and this runs once.
    unsafe { ndk_context::initialize_android_context(vm.as_ptr(), context.as_ptr()) };
    Ok(())
}

/// The OpenSSL under libgit2 finds no certificates on Android.
fn use_system_certificates() {
    let dirs: Vec<&Path> = tls::ANDROID_CA_DIRS.iter().map(Path::new).collect();
    if let Err(e) = tls::add_ca_dir(&dirs) {
        eprintln!("cerbo-rune: https remotes will fail: {e}");
    }
}

/// An app cannot carry a program to start, so the daemon is a thread. It
/// listens when this returns, and the window finds it as it does on a desktop.
fn start_daemon(dirs: CoreContext) -> Option<cerboid::Running> {
    let paths = DaemonPaths::for_user(&dirs.cache_dir);
    cerboid::spawn(cerboid::Config::new(dirs.into(), paths)).unwrap_or_else(|e| {
        // The window says so too.
        eprintln!("cerbo-rune: the daemon did not start: {e}");
        None
    })
}
