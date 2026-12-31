//! Changes agents ask for.

use crate::{ServiceResult, Services};
use cerbo_core::rpc::{ApprovalInfo, Call};

impl Services {
    /// The requests that wait for a person.
    pub fn approval_list(&self, vault: Option<&str>) -> ServiceResult<Vec<ApprovalInfo>> {
        self.call_as(Call::ApprovalList { vault: vault.map(Into::into) })
    }

    /// Answer one.
    pub fn approval_answer(&self, approval: u64, approve: bool) -> ServiceResult<()> {
        self.call(Call::ApprovalAnswer { approval, approve }).map(drop)
    }
}
