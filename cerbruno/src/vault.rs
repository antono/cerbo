//! Opening a vault and reading and saving its pages, through `cerbo-core`.

use std::collections::HashMap;
use std::path::PathBuf;

use cerbo_core::tree::{TreeNode, folder_tree};
use cerbo_core::{CerboContext, VaultContext, context, page, state, vault};

/// An open vault, with the text of each page as it was last read or written.
pub struct Vault {
    pub name: String,
    ctx: CerboContext,
    known: HashMap<String, String>,
}

/// What became of a save.
#[derive(Debug, PartialEq, Eq)]
pub enum Saved {
    /// The page on disk holds the text.
    Yes,
    /// Another program changed the page since it was opened; nothing was written.
    ChangedElsewhere,
}

impl Vault {
    /// Open the vault in `path`, or the one last active in Cerbo.
    pub fn open(path: Option<PathBuf>) -> Result<Vault, String> {
        let path = match path {
            // `cerbo.toml` is looked up in the folder, so a relative path is fine to check.
            Some(path) => {
                std::path::absolute(&path).map_err(|e| format!("{}: {e}", path.display()))?
            }
            None => last_active()?,
        };
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ctx = VaultContext::from_path(path)?.page_ctx();
        Ok(Vault {
            name,
            ctx,
            known: HashMap::new(),
        })
    }

    /// The object tree in the order the vault stores.
    pub fn tree(&self) -> Result<Vec<TreeNode>, String> {
        folder_tree(&self.ctx)
    }

    pub fn read(&mut self, uuid: &str) -> Result<String, String> {
        let text = page::page_read(&self.ctx, uuid.to_string())?;
        self.known.insert(uuid.to_string(), text.clone());
        Ok(text)
    }

    /// Save `text`, unless the page changed on disk since it was last read or
    /// saved here. An unchanged text is not written.
    pub fn save(&mut self, uuid: &str, text: &str) -> Result<Saved, String> {
        let on_disk = page::page_read(&self.ctx, uuid.to_string())?;
        if on_disk != text {
            if self.known.get(uuid) != Some(&on_disk) {
                return Ok(Saved::ChangedElsewhere);
            }
            self.write(uuid, text)?;
        }
        self.known.insert(uuid.to_string(), text.to_string());
        Ok(Saved::Yes)
    }

    /// Save `text` over whatever is on disk: the person chose their own text.
    pub fn overwrite(&mut self, uuid: &str, text: &str) -> Result<Saved, String> {
        self.write(uuid, text)?;
        self.known.insert(uuid.to_string(), text.to_string());
        Ok(Saved::Yes)
    }

    fn write(&mut self, uuid: &str, text: &str) -> Result<(), String> {
        let result = page::page_write(&self.ctx, uuid.to_string(), text.to_string());
        if result.is_err()
            && page::page_read(&self.ctx, uuid.to_string()).is_ok_and(|now| now == text)
        {
            // page.md is written before the files derived from it, so the next
            // save must not take our own text for someone else's.
            self.known.insert(uuid.to_string(), text.to_string());
        }
        result.map(|_| ())
    }
}

fn last_active() -> Result<PathBuf, String> {
    let ctx: CerboContext = context::CoreContext::new()?.into();
    let id = state::load_state(&ctx)?
        .active_vault_id
        .ok_or("No vault is open in Cerbo yet. Start with: cerbruno --vault <folder>")?;
    let vaults = vault::vault_list(&ctx)?.vaults;
    vaults
        .into_iter()
        .find(|v| v.id == id)
        .map(|v| v.path)
        .ok_or_else(|| "The vault last open in Cerbo is no longer registered. Start with: cerbruno --vault <folder>".into())
}
