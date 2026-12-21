//! The vault storage folder (spec `vault-storage`, "Storage folder"): the one
//! place per machine where Cerbo puts vaults unless told otherwise. A vault
//! there lives in `<storage>/<slug>.cerbo/` (see [`crate::vault_folder`]).
//!
//! The folder is `vaults_dir` of `storage.toml` in Cerbo's config folder (next
//! to `vaults.toml` and `git.toml`) when set, else `cerbo/vaults` under the
//! platform data folder:
//!
//! ```toml
//! vaults_dir = "~/vaults"
//! ```

use crate::CerboContext;
use std::path::{Path, PathBuf};

/// File name of the storage settings, in Cerbo's config folder.
pub const SETTINGS_FILE: &str = "storage.toml";

/// `<config_dir>/storage.toml`.
pub fn settings_path(config_dir: &Path) -> PathBuf {
    config_dir.join(SETTINGS_FILE)
}

#[derive(Debug, Default, serde::Deserialize)]
struct Settings {
    vaults_dir: Option<String>,
}

/// The machine's places the storage folder is resolved from.
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// The platform data folder (`$XDG_DATA_HOME`, else `~/.local/share`, on
    /// Linux and Android; `dirs::data_dir()` on macOS and Windows).
    pub data_dir: Option<PathBuf>,
    /// The home folder, for a `~` in `vaults_dir`.
    pub home: Option<PathBuf>,
}

impl Places {
    /// This process's places, from its environment.
    pub fn from_env() -> Self {
        let home = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from);
        Self { data_dir: platform_data_dir(home.as_deref()), home }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn platform_data_dir(home: Option<&Path>) -> Option<PathBuf> {
    // On Android the app points XDG_DATA_HOME at its private storage.
    xdg_data_dir(std::env::var_os("XDG_DATA_HOME"), home)
}

/// `$XDG_DATA_HOME` when set to an absolute path (the XDG spec ignores a
/// relative one), else `~/.local/share`.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn xdg_data_dir(xdg_data_home: Option<std::ffi::OsString>, home: Option<&Path>) -> Option<PathBuf> {
    xdg_data_home
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| home.map(|h| h.join(".local/share")))
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn platform_data_dir(_home: Option<&Path>) -> Option<PathBuf> {
    dirs::data_dir()
}

/// Where the storage folder is, without creating it: `vaults_dir` of
/// `<config_dir>/storage.toml` when set (a leading `~` is the home folder),
/// else `<data_dir>/cerbo/vaults`. A `storage.toml` that does not parse, or a
/// `vaults_dir` that is not an absolute path after `~` expansion, is an error
/// naming the file.
pub fn resolve(config_dir: &Path, places: &Places) -> Result<PathBuf, String> {
    let path = settings_path(config_dir);
    let settings = match std::fs::read_to_string(&path) {
        Ok(raw) => toml::from_str::<Settings>(&raw).map_err(|e| format!("{} does not parse: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(e) => return Err(format!("Cannot read {}: {e}", path.display())),
    };
    if let Some(dir) = settings.vaults_dir {
        let expanded = expand_home(&dir, places.home.as_deref())
            .map_err(|e| format!("{}: vaults_dir {dir:?}: {e}", path.display()))?;
        if !expanded.is_absolute() {
            return Err(format!(
                "{}: vaults_dir {dir:?} is not an absolute path (start it with / or ~)",
                path.display()
            ));
        }
        return Ok(expanded);
    }
    let data = places
        .data_dir
        .as_ref()
        .ok_or("No data folder: neither XDG_DATA_HOME nor HOME is set, so there is no place for the vault storage")?;
    Ok(data.join("cerbo").join("vaults"))
}

/// Expand a leading `~` (alone or followed by a path separator).
fn expand_home(dir: &str, home: Option<&Path>) -> Result<PathBuf, String> {
    let rest = match dir.strip_prefix('~') {
        None => return Ok(PathBuf::from(dir)),
        Some(rest) => rest,
    };
    if !(rest.is_empty() || rest.starts_with('/') || rest.starts_with(std::path::MAIN_SEPARATOR)) {
        return Err("only `~` or `~/...` is understood, not `~user`".to_string());
    }
    let home = home.ok_or("HOME is not set, so `~` cannot be expanded")?;
    let rest = rest.trim_start_matches(['/', std::path::MAIN_SEPARATOR]);
    Ok(if rest.is_empty() { home.to_path_buf() } else { home.join(rest) })
}

/// The storage folder for `config_dir` and `places`, created when missing.
pub fn storage_dir_with(config_dir: &Path, places: &Places) -> Result<PathBuf, String> {
    let dir = resolve(config_dir, places)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create the vault storage {}: {e}", dir.display()))?;
    Ok(dir)
}

/// The machine's vault storage folder, created on first use.
pub fn storage_dir(ctx: &CerboContext) -> Result<PathBuf, String> {
    storage_dir_with(&ctx.config_dir, &Places::from_env())
}

/// The folder a vault named `name` gets in storage: the first free of
/// `<storage>/<slug>.cerbo`, `<storage>/<slug>-2.cerbo`, … (spec
/// `vault-storage`, "Vault folder in storage").
pub fn vault_dir(storage: &Path, name: &str) -> Result<PathBuf, String> {
    Ok(crate::vault_folder::free_folder(storage, &crate::vault_folder::slug(name)?))
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    struct Env {
        tmp: TempDir,
    }

    impl Env {
        fn new() -> Self {
            Self { tmp: TempDir::new().unwrap() }
        }
        fn config(&self) -> PathBuf {
            self.tmp.path().join("config")
        }
        fn home(&self) -> PathBuf {
            self.tmp.path().join("home")
        }
        fn places(&self, data_dir: Option<PathBuf>) -> Places {
            Places { data_dir, home: Some(self.home()) }
        }
        fn write_settings(&self, text: &str) {
            std::fs::create_dir_all(self.config()).unwrap();
            std::fs::write(settings_path(&self.config()), text).unwrap();
        }
    }

    #[test]
    fn default_is_cerbo_vaults_under_the_data_folder() {
        let env = Env::new();
        let data = env.tmp.path().join("xdg-data");
        let dir = storage_dir_with(&env.config(), &env.places(Some(data.clone()))).unwrap();
        assert_eq!(dir, data.join("cerbo/vaults"));
        assert!(dir.is_dir(), "created on first use");
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    #[test]
    fn linux_data_folder_falls_back_to_local_share() {
        // Spec "Default folder on Linux": XDG_DATA_HOME unset, no storage.toml.
        let env = Env::new();
        let places = Places { data_dir: None, home: Some(env.home()) };
        let fallback = Places { data_dir: Some(env.home().join(".local/share")), ..places.clone() };
        assert_eq!(
            resolve(&env.config(), &fallback).unwrap(),
            env.home().join(".local/share/cerbo/vaults")
        );
        // What `from_env` computes for an unset XDG_DATA_HOME.
        assert_eq!(xdg_data_dir(None, Some(&env.home())), Some(env.home().join(".local/share")));
        assert_eq!(
            xdg_data_dir(Some("/xdg/data".into()), Some(&env.home())),
            Some(PathBuf::from("/xdg/data"))
        );
        // An empty or relative XDG_DATA_HOME is ignored, as the XDG spec says.
        assert_eq!(xdg_data_dir(Some("".into()), Some(&env.home())), Some(env.home().join(".local/share")));
        assert_eq!(xdg_data_dir(Some("rel".into()), Some(&env.home())), Some(env.home().join(".local/share")));
    }

    #[test]
    fn override_expands_home() {
        // Spec "Override": vaults_dir = "~/vaults".
        let env = Env::new();
        env.write_settings("vaults_dir = \"~/vaults\"\n");
        let dir = storage_dir_with(&env.config(), &env.places(Some(env.tmp.path().join("data")))).unwrap();
        assert_eq!(dir, env.home().join("vaults"));
        assert!(dir.is_dir());
        assert!(!env.tmp.path().join("data/cerbo/vaults").exists(), "the default is not created");
    }

    #[test]
    fn override_absolute_and_bare_tilde() {
        let env = Env::new();
        let abs = env.tmp.path().join("elsewhere");
        env.write_settings(&format!("vaults_dir = {:?}\n", abs.display().to_string()));
        assert_eq!(resolve(&env.config(), &env.places(None)).unwrap(), abs);
        env.write_settings("vaults_dir = \"~\"\n");
        assert_eq!(resolve(&env.config(), &env.places(None)).unwrap(), env.home());
    }

    #[test]
    fn file_without_vaults_dir_keeps_the_default() {
        let env = Env::new();
        env.write_settings("# nothing set\n");
        let data = env.tmp.path().join("data");
        assert_eq!(resolve(&env.config(), &env.places(Some(data.clone()))).unwrap(), data.join("cerbo/vaults"));
    }

    #[test]
    fn broken_settings_file_is_an_error_naming_it() {
        let env = Env::new();
        env.write_settings("vaults_dir = [unclosed\n");
        let err = storage_dir_with(&env.config(), &env.places(Some(env.tmp.path().join("data")))).unwrap_err();
        assert!(err.contains(&settings_path(&env.config()).display().to_string()), "{err}");
        assert!(!env.tmp.path().join("data/cerbo").exists(), "nothing is created");
    }

    #[test]
    fn wrong_type_is_an_error_naming_the_file() {
        let env = Env::new();
        env.write_settings("vaults_dir = 137\n");
        let err = resolve(&env.config(), &env.places(None)).unwrap_err();
        assert!(err.contains(SETTINGS_FILE), "{err}");
    }

    #[test]
    fn relative_or_tilde_user_is_refused() {
        let env = Env::new();
        env.write_settings("vaults_dir = \"vaults\"\n");
        let err = resolve(&env.config(), &env.places(None)).unwrap_err();
        assert!(err.contains(SETTINGS_FILE) && err.contains("absolute"), "{err}");
        env.write_settings("vaults_dir = \"~bob/vaults\"\n");
        let err = resolve(&env.config(), &env.places(None)).unwrap_err();
        assert!(err.contains(SETTINGS_FILE), "{err}");
    }

    #[test]
    fn no_data_folder_is_an_error() {
        let env = Env::new();
        let err = resolve(&env.config(), &Places::default()).unwrap_err();
        assert!(err.contains("XDG_DATA_HOME"), "{err}");
    }

    #[test]
    fn vault_dir_is_named_by_slug() {
        let tmp = TempDir::new().unwrap();
        assert_eq!(vault_dir(tmp.path(), "My Notes").unwrap(), tmp.path().join("my-notes.cerbo"));
        std::fs::create_dir(tmp.path().join("my-notes.cerbo")).unwrap();
        assert_eq!(vault_dir(tmp.path(), "My Notes").unwrap(), tmp.path().join("my-notes-2.cerbo"));
        assert!(vault_dir(tmp.path(), "!!!").is_err());
    }
}
