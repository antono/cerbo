//! The command line.

use std::ffi::OsString;
use std::path::PathBuf;

use cerbruno_shell::{Start, VaultChoice};
use rune::tooling::{FlagValue, flags};

pub const USAGE: &str = "cerbo-rune: a native desktop UI for Cerbo vaults (experimental)

Usage: cerbo-rune [--vault <folder>] [--page <uuid>] [--snap <file>.png] [<link>]

  <link>              a cerbo: link whose object to open, in its own vault
  --vault <folder>    the vault to open (default: the one last open in Cerbo)
  --page <uuid>       the page to open first
  --snap <file>.png   draw the window into a file, without a display, and exit
                      (with --theme dark|light, --size WxH, --scale N; only in a
                      build for developers)
  -V, --version       show the version and exit
  -h, --help          show this text and exit";

/// Whether Rune reads its own flags, such as `--snap`, in this build.
const RUNE_FLAGS: bool = cfg!(any(debug_assertions, feature = "e2e"));

pub enum Asked {
    Help,
    Version,
    Window { start: Start, link: Option<String> },
}

/// What the arguments after the name of the program ask for.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Asked, String> {
    let mut start = Start::default();
    let mut link = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let unknown = || format!("unknown argument: {}", arg.to_string_lossy());
        let word = arg.to_str().ok_or_else(unknown)?;
        match word {
            "--help" | "-h" => return Ok(Asked::Help),
            "--version" | "-V" => return Ok(Asked::Version),
            "--vault" => {
                let folder = args.next().ok_or("--vault needs a folder")?;
                start.vault = VaultChoice::Folder(PathBuf::from(folder));
            }
            "--page" => {
                let page = args.next().and_then(|p| p.into_string().ok());
                start.page = Some(page.ok_or("--page needs the uuid of a page")?);
            }
            _ if word.starts_with("cerbo:") && link.is_none() => link = Some(word.to_owned()),
            _ => {
                let (name, value) = word.split_once('=').unzip();
                let name = name.unwrap_or(word);
                let flag = flags().iter().find(|f| f.name == name);
                let flag = flag.ok_or_else(unknown)?;
                if !RUNE_FLAGS {
                    return Err(format!("{name} works only in a build for developers"));
                }
                start.wait |= name == "--snap";
                if matches!(flag.value, FlagValue::Required(_)) && value.is_none() {
                    args.next().ok_or_else(|| format!("{name} needs a value"))?;
                }
            }
        }
    }
    Ok(Asked::Window { start, link })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "cerbo:///f1000137-0000-4000-8000-000000000001";

    fn ask(args: &[&str]) -> Result<Asked, String> {
        parse(args.iter().map(OsString::from))
    }

    fn window(args: &[&str]) -> (Start, Option<String>) {
        match ask(args) {
            Ok(Asked::Window { start, link }) => (start, link),
            Ok(_) => panic!("{args:?} opens no window"),
            Err(e) => panic!("{args:?}: {e}"),
        }
    }

    fn error(args: &[&str]) -> String {
        ask(args)
            .err()
            .unwrap_or_else(|| panic!("{args:?} is fine"))
    }

    #[test]
    fn a_vault_a_page_and_a_link_are_understood() {
        let (start, link) = window(&["--vault", "notes.cerbo", "--page", "137", LINK]);
        let VaultChoice::Folder(folder) = start.vault else {
            panic!("the folder was given");
        };
        assert_eq!(folder, PathBuf::from("notes.cerbo"));
        assert_eq!(start.page.as_deref(), Some("137"));
        assert_eq!(link.as_deref(), Some(LINK));
        assert!(!start.wait);
        assert!(window(&[]).1.is_none());
    }

    #[test]
    fn what_is_not_known_or_not_complete_is_an_error() {
        for wrong in ["--valt", "-x", "notes.cerbo", "--info", "--debug"] {
            assert_eq!(error(&[wrong]), format!("unknown argument: {wrong}"));
        }
        assert_eq!(error(&[LINK, LINK]), format!("unknown argument: {LINK}"));
        assert_eq!(error(&["--vault"]), "--vault needs a folder");
        assert_eq!(error(&["--page"]), "--page needs the uuid of a page");
    }

    #[test]
    fn the_flags_of_rune_are_left_to_rune() {
        if !RUNE_FLAGS {
            let why = "--snap works only in a build for developers";
            return assert_eq!(error(&["--snap", "a.png"]), why);
        }
        let args = ["--snap", "a.png", "--theme=dark", "--size", "360x480", LINK];
        let (start, link) = window(&args);
        assert!(start.wait && link.is_some());
        let (start, _) = window(&["--inspect-socket", "a.sock", "--page", "137"]);
        assert!(!start.wait);
        assert_eq!(start.page.as_deref(), Some("137"));
        assert_eq!(error(&["--snap"]), "--snap needs a value");
    }

    #[test]
    fn help_and_version_open_no_window() {
        for arg in ["--help", "-h"] {
            assert!(matches!(ask(&[arg]), Ok(Asked::Help)));
        }
        for arg in ["--version", "-V"] {
            assert!(matches!(ask(&[arg]), Ok(Asked::Version)));
        }
    }
}
