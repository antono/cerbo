//! What cerbruno does before its first vault opens and after its last.

use std::path::Path;

use cerbo_core::app_lock::{self, AppLock};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::{migration, temporary, vault_move};

use crate::{Backend, Notice, lock};

/// The first job of the `Files` lane.
pub(crate) fn prepare(backend: &Backend) {
    let mut warnings = Vec::new();
    let mut warn = |result: Result<(), String>| warnings.extend(result.err());
    let dirs = backend.dirs();
    warn(migration::migrate_if_needed(dirs).map(drop));

    // Earlier builds named vault folders by the id of the vault.
    let daemon = backend.daemon().paths();
    let (_, kept) =
        vault_move::rename_id_folders(dirs, |id, _| vault_move::close_in_daemon(daemon, id));
    kept.into_iter().for_each(|w| warn(Err(w)));

    match AppLock::shared(&dirs.cache_dir) {
        Ok(presence) => {
            *lock(&backend.0.presence) = Some(presence);
            // What an app that was killed left behind.
            warn(clear_temporary(backend));
        }
        Err(e) => warn(Err(e)),
    }
    if !warnings.is_empty() {
        backend.notify(Notice::Warnings(warnings));
    }
}

/// Delete the temporary objects of every vault, unless another app shows them.
pub(crate) fn clear_temporary(backend: &Backend) -> Result<(), String> {
    let cache = &backend.dirs().cache_dir;
    if is_only_app(cache, backend.daemon().paths()) {
        temporary::clear(cache)?;
    }
    Ok(())
}

/// Whether no other app runs. Call it while holding the shared app lock.
///
/// Trying the exclusive lock would not tell: `cerboid` holds the shared one as
/// long as it runs, and it outlives the apps. So look at who holds it.
fn is_only_app(cache: &Path, daemon: &DaemonPaths) -> bool {
    // No other app gets at this storage, and the list is out of reach.
    if cfg!(target_os = "android") {
        return true;
    }
    use std::os::unix::fs::MetadataExt;
    let Ok(file) = std::fs::metadata(app_lock::lock_path(cache)) else {
        return false;
    };
    let Ok(locks) = std::fs::read_to_string("/proc/locks") else {
        return false;
    };
    let me = std::process::id();
    let daemon = daemon.lock_pid().filter(|_| daemon.daemon_alive());
    let holders = holders(&locks, file.ino());
    // Not seeing our own lock means the list cannot be trusted.
    holders.contains(&me) && holders.iter().all(|pid| *pid == me || Some(*pid) == daemon)
}

/// The processes with a `flock` on the file `inode`, from `/proc/locks`:
/// `1: FLOCK  ADVISORY  READ 4913 103:05:12583797 0 EOF`.
fn holders(locks: &str, inode: u64) -> Vec<u32> {
    let holder = |line: &str| {
        let mut fields = line.split_whitespace().skip(1);
        if fields.next()? != "FLOCK" {
            return None;
        }
        let pid = fields.nth(2)?.parse().ok()?;
        let on = fields.next()?.rsplit(':').next()?.parse::<u64>().ok()?;
        (on == inode).then_some(pid)
    };
    locks.lines().filter_map(holder).collect()
}

#[cfg(test)]
mod tests {
    use super::holders;

    #[test]
    fn only_flocks_on_the_file_count() {
        let locks = "\
1: POSIX  ADVISORY  WRITE 11 103:05:137 0 EOF
2: FLOCK  ADVISORY  READ 12 103:05:137 0 EOF
2: -> FLOCK  ADVISORY  WRITE 13 103:05:137 0 EOF
3: FLOCK  ADVISORY  WRITE 14 103:05:1370 0 EOF
4: FLOCK  ADVISORY  READ 15 00:2a:137 0 EOF
";
        assert_eq!(holders(locks, 137), [12, 15]);
    }
}
