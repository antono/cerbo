//! Canvas objects.

use crate::{ServiceResult, Services};
use cerbo_core::canvas::{self, CanvasObject};
use cerbo_core::canvas_edit::{self, CanvasEditResult, CanvasOp};

impl Services {
    /// The canvas and its version.
    pub fn canvas_read(&self, vault: &str, uuid: &str) -> ServiceResult<CanvasObject> {
        Ok(canvas::canvas_read(&self.object_ctx(vault, uuid)?, uuid)?)
    }

    /// Apply edits. With `base_version`, refused when the canvas changed
    /// since: the message then starts with `cerbo_core::canvas::STALE_VERSION`.
    pub fn canvas_edit(
        &self,
        vault: &str,
        uuid: &str,
        ops: Vec<CanvasOp>,
        base_version: Option<&str>,
    ) -> ServiceResult<CanvasEditResult> {
        let ctx = self.object_ctx(vault, uuid)?;
        self.changing(|| canvas_edit::canvas_edit(&ctx, uuid, ops, base_version))
    }
}
