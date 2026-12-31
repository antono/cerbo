//! Handing a file or folder to the system's default program.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Programs that open a path, the first one installed is used.
const OPENERS: [&[&str]; 2] = [&["xdg-open"], &["gio", "open"]];
/// How long a failure of the opener is waited for. Some openers stay until the
/// opened program ends, so running longer is no failure.
const PATIENCE: Duration = Duration::from_secs(2);

pub(super) fn open_path(path: &Path) -> Result<(), String> {
    open_with(&OPENERS, path)
}

fn open_with(openers: &[&[&str]], path: &Path) -> Result<(), String> {
    let failed = |why: String| format!("Could not open {}: {why}", path.display());
    for opener in openers {
        let started = Command::new(opener[0])
            .args(&opener[1..])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match started {
            Ok(child) => child,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(failed(e.to_string())),
        };
        let until = Instant::now() + PATIENCE;
        while Instant::now() < until {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(_)) => return Err(failed("the system has no program for it".into())),
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => return Err(failed(e.to_string())),
            }
        }
        // Reap it whenever it ends.
        std::thread::spawn(move || child.wait());
        return Ok(());
    }
    Err(failed("neither xdg-open nor gio is installed".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_opener_is_skipped_and_a_failing_one_told() {
        let path = Path::new("/tmp/137.pdf");
        assert!(open_with(&[&["cerbo-no-such-opener"], &["true"]], path).is_ok());
        let err = open_with(&[&["false"], &["true"]], path).unwrap_err();
        assert!(err.contains("/tmp/137.pdf") && err.contains("no program"), "{err}");
        assert!(open_with(&[&["cerbo-no-such-opener"]], path).unwrap_err().contains("xdg-open"));
    }
}
