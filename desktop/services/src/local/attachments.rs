//! Attachments: files and pictures kept in the vault.

use super::opener::open_path;
use crate::{ServiceError, ServiceResult, Services};
use cerbo_core::http::{fetch_bytes, fetched_file_name};
use cerbo_core::object::{self, AttachmentInfo};
use cerbo_core::rpc::CODE_NOT_FETCHED;
use std::path::{Path, PathBuf};

/// Largest download `attachment_fetch` stores.
const FETCH_LIMIT: u64 = 256 * 1024 * 1024;

/// A web address stored as an attachment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedAttachment {
    pub uuid: String,
    /// The file name it was stored under, which is also its title.
    pub name: String,
}

impl Services {
    /// The attachments a page links to.
    pub fn attachment_list(&self, vault: &str, page: &str) -> ServiceResult<Vec<AttachmentInfo>> {
        Ok(object::attachment_infos(&self.vault_ctx(vault)?, page)?)
    }

    /// Store a file; it takes the page's folder. Answers the uuid.
    pub fn attachment_add(&self, vault: &str, page: Option<&str>, file: &Path) -> ServiceResult<String> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| match page {
            Some(page) => object::attachment_add(&ctx, page, file),
            None => {
                let name = file.file_name().ok_or("Invalid file path")?.to_string_lossy();
                object::attachment_add_file_in(&ctx, file, &name, None)
            }
        })
    }

    /// Store bytes (a pasted picture) under `name`.
    pub fn attachment_add_bytes(
        &self,
        vault: &str,
        page: Option<&str>,
        name: &str,
        bytes: &[u8],
    ) -> ServiceResult<String> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| object::attachment_add_bytes_to_page(&ctx, page, name, bytes))
    }

    /// Download an `http(s)` address into an attachment, at most 256 MiB.
    pub fn attachment_fetch(
        &self,
        vault: &str,
        page: Option<&str>,
        url: &str,
        fallback_name: &str,
    ) -> ServiceResult<FetchedAttachment> {
        let ctx = self.vault_ctx(vault)?;
        let (bytes, content_type) = fetch_bytes(url, FETCH_LIMIT)?;
        let name = fetched_file_name(url, content_type.as_deref(), fallback_name);
        let uuid = self.changing(|| object::attachment_add_bytes_to_page(&ctx, page, &name, &bytes))?;
        Ok(FetchedAttachment { uuid, name })
    }

    /// Move an attachment to the trash.
    pub fn attachment_delete(&self, vault: &str, uuid: &str) -> ServiceResult<()> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| object::attachment_delete(&ctx, uuid))
    }

    /// The attachment's file on disk, for a picture or a PDF. Fails with
    /// `CODE_NOT_FETCHED` when only its LFS pointer is there.
    pub fn attachment_path(&self, vault: &str, uuid: &str) -> ServiceResult<PathBuf> {
        let ctx = self.vault_ctx(vault)?;
        let path = object::attachment_file_path(&ctx, uuid)?;
        match object::not_downloaded_error(&ctx, uuid) {
            Some(why) => Err(ServiceError::new(CODE_NOT_FETCHED, why)),
            None => Ok(path),
        }
    }

    /// Open the file with the system's default program.
    pub fn attachment_open(&self, vault: &str, uuid: &str) -> ServiceResult<()> {
        Ok(open_path(&self.attachment_path(vault, uuid)?)?)
    }
}
