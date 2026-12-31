//! Pages: text, title, folder, caret.

use crate::{ServiceResult, Services};
use cerbo_core::cursor_positions::{self, CursorPosition};
use cerbo_core::page::{self, PageMeta};

impl Services {
    /// Every page with its title and folder.
    pub fn page_list(&self, vault: &str) -> ServiceResult<Vec<PageMeta>> {
        Ok(page::page_list(&self.vault_ctx(vault)?)?)
    }

    /// The page's Markdown.
    pub fn page_read(&self, vault: &str, uuid: &str) -> ServiceResult<String> {
        Ok(page::page_read(&self.object_ctx(vault, uuid)?, uuid.into())?)
    }

    /// Save the page's Markdown and answer the text now on disk: links that
    /// name this vault are stored without its id, everything else byte for
    /// byte. The watcher does not report this app's own save.
    pub fn page_write(&self, vault: &str, uuid: &str, content: &str) -> ServiceResult<String> {
        let ctx = self.object_ctx(vault, uuid)?;
        let stored = match cerbo_core::vault_identity::read(&ctx.config_dir) {
            Ok(Some(id)) => cerbo_core::uri::relativize_text(content, &id),
            _ => content.to_string(),
        };
        let watched = self.is_open(vault) && ctx.config_dir == self.vault_root(vault)?;
        if watched {
            self.local.own_writes.expect(vault, uuid, stored.clone());
        }
        match self.changing(|| page::page_write(&ctx, uuid.into(), content.into())) {
            Ok(_) => Ok(stored),
            Err(e) => {
                if watched {
                    self.local.own_writes.forget_last(vault, uuid);
                }
                Err(e)
            }
        }
    }

    /// A new page; answers its uuid.
    pub fn page_create(&self, vault: &str, title: &str, folder: Option<&str>) -> ServiceResult<String> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| page::page_create_with_metadata(&ctx, title.into(), None, in_folder(folder)))
    }

    /// A new page typed as `class`, a prefixed name or `<IRI>`.
    pub fn page_create_of_class(
        &self,
        vault: &str,
        title: &str,
        class: &str,
        folder: Option<&str>,
    ) -> ServiceResult<String> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| cerbo_core::class_pages::page_create_of_class(&ctx, title.into(), class, in_folder(folder)))
    }

    /// Where the caret was in this page.
    pub fn cursor_load(&self, vault: &str, uuid: &str) -> ServiceResult<Option<CursorPosition>> {
        Ok(cursor_positions::load_cursor_position(self.context(), vault, uuid)?)
    }

    /// Remember where the caret is. Positions of deleted pages are dropped.
    pub fn cursor_save(
        &self,
        vault: &str,
        uuid: &str,
        line: u32,
        column: u32,
        scroll_top: Option<f64>,
    ) -> ServiceResult<()> {
        let position = CursorPosition { line, column, scroll_top: scroll_top.unwrap_or(0.0) };
        // A vault that is not on the list keeps every entry.
        let objects = self.vault_root(vault).ok().map(|root| cerbo_core::layout::objects_dir(&root));
        Ok(cursor_positions::save_cursor_position(self.context(), vault, uuid, position, |page| {
            objects.as_ref().is_none_or(|dir| dir.join(page).exists())
        })?)
    }
}

fn in_folder(folder: Option<&str>) -> Option<String> {
    folder.filter(|f| !f.is_empty()).map(str::to_string)
}
