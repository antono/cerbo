//! Prints which behaviours of `parity.toml` have a test that passed, from what
//! a test run wrote into `$CERBRUNO_COVERAGE_DIR`. Fails when they are too few.

use std::path::Path;
use std::process::ExitCode;

use cerbruno_testkit::parity::{COVERAGE_DIR, NEEDED, Report};

fn main() -> ExitCode {
    let Some(dir) = std::env::var_os(COVERAGE_DIR) else {
        eprintln!(
            "Set {COVERAGE_DIR} to an empty folder, run the tests with it, then this program."
        );
        return ExitCode::FAILURE;
    };
    match Report::read(Path::new(&dir)) {
        Ok(report) => {
            print!("{}", report.text());
            if report.covered() < NEEDED {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
