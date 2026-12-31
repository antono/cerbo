//! Importing an Obsidian or Tolaria vault.

use crate::{AppEvent, ServiceResult, Services};
use cerbo_core::vault_import::{self, Detection, Format, ImportOptions, ImportReport, ReportVault};
use cerbo_core::{CerboContext, VaultContext, vault};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportTarget {
    Existing { vault: String },
    New { path: PathBuf, name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportPhase {
    /// Writing the notes beside the vault.
    Staging,
    /// Moving them into it.
    Committing,
    /// Updating the search index; it has no count.
    Indexing,
}

/// `done` and `total` count within the phase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportProgress {
    pub phase: ImportPhase,
    pub done: usize,
    pub total: usize,
}

impl ImportProgress {
    fn of(p: &vault_import::Progress) -> Self {
        let phase = match p.phase {
            "staging" => ImportPhase::Staging,
            "committing" => ImportPhase::Committing,
            _ => ImportPhase::Indexing,
        };
        Self { phase, done: p.done, total: p.total }
    }

    /// How far the whole import is, from 0 to 1.
    pub fn fraction(&self) -> f64 {
        let within = if self.total > 0 { (self.done as f64 / self.total as f64).min(1.0) } else { 0.0 };
        match self.phase {
            ImportPhase::Staging => within * 0.45,
            ImportPhase::Committing => 0.45 + within * 0.45,
            ImportPhase::Indexing => 0.95,
        }
    }

    /// What it is doing, for the progress bar.
    pub fn label(&self) -> String {
        match self.phase {
            ImportPhase::Staging => format!("Preparing {} of {}", self.done, self.total),
            ImportPhase::Committing => format!("Adding to the vault {} of {}", self.done, self.total),
            ImportPhase::Indexing => "Updating the search index…".into(),
        }
    }
}

impl Services {
    /// What the folder looks like; `None` for neither format.
    pub fn import_detect(&self, source: &Path) -> ServiceResult<Option<Detection>> {
        Ok(detect(source)?)
    }

    /// The dry run: reads the source, writes nothing.
    pub fn import_plan(&self, source: &Path, format: Format) -> ServiceResult<ImportReport> {
        Ok(vault_import::plan_import(source, Some(format))?.report())
    }

    /// Import. Everything that can fail beforehand fails before the first write.
    /// `AppEvent::Import` tells how far it is.
    pub fn import_run(
        &self,
        source: &Path,
        format: Format,
        target: &ImportTarget,
        force: bool,
    ) -> ServiceResult<ImportReport> {
        let mut tell = |p| self.emit(AppEvent::Import(ImportProgress::of(&p)));
        self.changing(|| run(self.context(), source, format, target, force, &mut tell))
    }
}

fn detect(source: &Path) -> Result<Option<Detection>, String> {
    match vault_import::detect(source, None) {
        Ok(d) => Ok(Some(d)),
        Err(e) if e == vault_import::UNDETECTABLE => Ok(None),
        Err(e) => Err(e),
    }
}

fn run(
    ctx: &CerboContext,
    source: &Path,
    format: Format,
    target: &ImportTarget,
    force: bool,
    tell: &mut dyn FnMut(vault_import::Progress),
) -> Result<ImportReport, String> {
    let plan = vault_import::plan_import(source, Some(format))?;
    let in_vault = |root: &Path| VaultContext { vault_path: root.to_path_buf(), global: ctx.clone() };
    let vault = match target {
        ImportTarget::Existing { vault: id } => {
            let v = vault::vault_list(ctx)?
                .vaults
                .into_iter()
                .find(|v| v.id == *id)
                .ok_or_else(|| format!("Vault not found: {id}"))?;
            vault_import::check_target_outside_source(&plan.source, &v.path)?;
            cerbo_core::layout::require_vault(&v.path)?;
            if !force {
                vault_import::check_repeat(&in_vault(&v.path), &plan)?;
            }
            v
        }
        ImportTarget::New { path, name } => {
            vault::check_new_vault_dir(path)?;
            vault_import::check_target_outside_source(&plan.source, path)?;
            vault::vault_create(ctx, path, name.clone(), true)?.0
        }
    };
    let options = ImportOptions { force };
    let mut report = vault_import::run_import_with_progress(&in_vault(&vault.path), &plan, options, tell)?;
    let path = report.vault.as_ref().map_or_else(|| vault.path.display().to_string(), |v| v.path.clone());
    report.vault = Some(ReportVault { id: Some(vault.id), name: Some(vault.name), path });
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/tests/fixtures/import").join(name)
    }

    fn ctx(tmp: &TempDir) -> CerboContext {
        CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") }
    }

    fn new_target(tmp: &TempDir, dir: &str) -> ImportTarget {
        ImportTarget::New { path: tmp.path().join(format!("{dir}.cerbo")), name: dir.into() }
    }

    fn import(ctx: &CerboContext, target: &ImportTarget, force: bool) -> Result<ImportReport, String> {
        run(ctx, &fixture("obsidian"), Format::Obsidian, target, force, &mut |_| {})
    }

    #[test]
    fn detects_each_format_and_reports_none_for_a_plain_folder() {
        assert_eq!(detect(&fixture("obsidian")).unwrap().unwrap().format, Format::Obsidian);
        assert_eq!(detect(&fixture("tolaria")).unwrap().unwrap().format, Format::Tolaria);
        assert!(detect(TempDir::new().unwrap().path()).unwrap().is_none());
    }

    #[test]
    fn imports_into_a_new_vault_and_registers_it() {
        let tmp = TempDir::new().unwrap();
        let ctx = ctx(&tmp);
        let report = import(&ctx, &new_target(&tmp, "v"), false).unwrap();
        assert!(!report.dry_run);
        let v = report.vault.unwrap();
        assert_eq!(v.name.as_deref(), Some("v"));
        assert!(vault::vault_list(&ctx).unwrap().vaults.iter().any(|x| Some(&x.id) == v.id.as_ref()));
    }

    #[test]
    fn progress_runs_through_the_phases_and_never_back() {
        let tmp = TempDir::new().unwrap();
        let mut seen: Vec<ImportProgress> = Vec::new();
        let source = fixture("obsidian");
        run(&ctx(&tmp), &source, Format::Obsidian, &new_target(&tmp, "v"), false, &mut |p| {
            seen.push(ImportProgress::of(&p));
        })
        .unwrap();
        for phase in [ImportPhase::Staging, ImportPhase::Committing] {
            let last = seen.iter().rfind(|p| p.phase == phase).unwrap();
            assert_eq!(last.done, last.total);
        }
        assert_eq!(seen.last().unwrap().phase, ImportPhase::Indexing);
        assert!(seen.windows(2).all(|w| w[0].fraction() <= w[1].fraction()), "{seen:?}");
    }

    #[test]
    fn progress_names_its_phase() {
        let at = |phase| ImportProgress { phase, done: 7, total: 137 };
        assert_eq!(at(ImportPhase::Staging).label(), "Preparing 7 of 137");
        assert_eq!(at(ImportPhase::Committing).label(), "Adding to the vault 7 of 137");
        assert_eq!(at(ImportPhase::Indexing).label(), "Updating the search index…");
        assert_eq!(ImportProgress { phase: ImportPhase::Staging, done: 0, total: 0 }.fraction(), 0.0);
    }

    #[test]
    fn a_repeated_import_is_refused_unless_forced() {
        let tmp = TempDir::new().unwrap();
        let ctx = ctx(&tmp);
        let id = import(&ctx, &new_target(&tmp, "v"), false).unwrap().vault.unwrap().id.unwrap();
        let again = ImportTarget::Existing { vault: id };
        assert!(import(&ctx, &again, false).is_err());
        assert!(import(&ctx, &again, true).is_ok());
    }

    #[test]
    fn a_target_inside_the_source_is_refused_before_any_write() {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(src.join(".obsidian")).unwrap();
        std::fs::write(src.join("a.md"), "hi").unwrap();
        let inside = src.join("vault");
        let target = ImportTarget::New { path: inside.clone(), name: "x".into() };
        let err = run(&ctx(&tmp), &src, Format::Obsidian, &target, false, &mut |_| {}).unwrap_err();
        assert!(err.contains("inside the source"), "{err}");
        assert!(!inside.exists());
    }

    #[test]
    fn an_unknown_vault_and_a_folder_that_is_not_empty_fail() {
        let tmp = TempDir::new().unwrap();
        let ctx = ctx(&tmp);
        let err = import(&ctx, &ImportTarget::Existing { vault: "nope".into() }, false).unwrap_err();
        assert!(err.contains("Vault not found"), "{err}");
        let full = tmp.path().join("full.cerbo");
        std::fs::create_dir_all(&full).unwrap();
        std::fs::write(full.join("x"), "").unwrap();
        let err = import(&ctx, &new_target(&tmp, "full"), false).unwrap_err();
        assert!(err.contains("not empty"), "{err}");
    }
}
