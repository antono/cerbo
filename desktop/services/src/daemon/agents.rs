//! Agent programs and their sessions.

use crate::{ServiceError, ServiceResult, Services};
use cerbo_core::rpc::{
    AgentChoice, AgentInfo, AgentKind, AgentOptionsInfo, Call, MAX_ATTACHMENT_BYTES, MAX_ATTACHMENTS,
    MAX_MESSAGE_ATTACHMENT_BYTES, MessageFile, OpenState, PageRef, SessionEvent, SessionInfo,
};
use std::path::PathBuf;

const MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OutgoingMessage {
    pub text: String,
    pub context: Vec<PageRef>,
    /// What the window shows.
    pub open: Option<OpenState>,
    pub attachments: Vec<MessageFile>,
}

/// A picture pasted into a message, as PNG, within a file's limit.
pub fn pasted_picture(png: &[u8]) -> ServiceResult<MessageFile> {
    if png.len() as u64 > MAX_ATTACHMENT_BYTES {
        return Err(ServiceError::failed(format!(
            "the picture on the clipboard is over {} MiB",
            MAX_ATTACHMENT_BYTES / MIB
        )));
    }
    Ok(MessageFile::from_bytes("pasted-image.png", "image/png", png))
}

/// Read `paths`; a file over the limit is refused by name before it is read.
fn read_files(paths: &[PathBuf]) -> Result<Vec<MessageFile>, String> {
    if paths.len() > MAX_ATTACHMENTS {
        return Err(format!("a message takes at most {MAX_ATTACHMENTS} attachments"));
    }
    let mut total = 0;
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let name = path.file_name().map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
        let meta = std::fs::metadata(path).map_err(|e| format!("{name}: {e}"))?;
        if !meta.is_file() {
            return Err(format!("{name} is not a file"));
        }
        if meta.len() > MAX_ATTACHMENT_BYTES {
            return Err(format!("{name} is over {} MiB", MAX_ATTACHMENT_BYTES / MIB));
        }
        total += meta.len();
        if total > MAX_MESSAGE_ATTACHMENT_BYTES {
            return Err(format!(
                "the attachments of a message may be {} MiB together at most",
                MAX_MESSAGE_ATTACHMENT_BYTES / MIB
            ));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
        // No media type: the daemon tells it by the name.
        files.push(MessageFile::from_bytes(name, "", &bytes));
    }
    Ok(files)
}

impl Services {
    /// The agent programs, and why one cannot be used.
    pub fn agent_list(&self) -> ServiceResult<Vec<AgentInfo>> {
        self.call_as(Call::AgentList {})
    }

    /// The models and efforts an agent offers.
    pub fn agent_options(&self, agent: AgentKind) -> ServiceResult<AgentOptionsInfo> {
        self.call_as(Call::AgentOptions { agent })
    }

    /// The model and effort of new sessions.
    pub fn agent_defaults_set(
        &self,
        agent: AgentKind,
        model: Option<&str>,
        effort: Option<&str>,
    ) -> ServiceResult<AgentOptionsInfo> {
        self.call_as(Call::AgentDefaultsSet { agent, model: model.map(Into::into), effort: effort.map(Into::into) })
    }

    /// Start a session, or continue an ended one. Answers at once, in the
    /// state `starting`; `idle` or `failed` follows as an event.
    pub fn session_create(
        &self,
        vault: &str,
        agent: AgentKind,
        resume_from: Option<&str>,
    ) -> ServiceResult<SessionInfo> {
        self.call_as(Call::SessionCreate {
            vault: vault.into(),
            agent,
            resume_from: resume_from.map(Into::into),
            ephemeral: false,
            text_only: false,
        })
    }

    /// Send a message; the answer comes as events.
    pub fn session_send(&self, session: &str, message: &OutgoingMessage) -> ServiceResult<()> {
        let OutgoingMessage { text, context, open, attachments } = message.clone();
        self.call(Call::SessionSend { session: session.into(), text, context, open, attachments }).map(drop)
    }

    /// Stop the running turn.
    pub fn session_cancel(&self, session: &str) -> ServiceResult<()> {
        self.call(Call::SessionCancel { session: session.into() }).map(drop)
    }

    /// Change a live session's model or effort.
    pub fn session_option_set(&self, session: &str, option: &str, value: &str) -> ServiceResult<Vec<AgentChoice>> {
        self.call_as(Call::SessionOptionSet { session: session.into(), option: option.into(), value: value.into() })
    }

    /// End a session; its feed stays.
    pub fn session_end(&self, session: &str) -> ServiceResult<()> {
        self.call(Call::SessionEnd { session: session.into() }).map(drop)
    }

    /// Sessions of a vault, or of every vault.
    pub fn session_list(&self, vault: Option<&str>) -> ServiceResult<Vec<SessionInfo>> {
        self.call_as(Call::SessionList { vault: vault.map(Into::into) })
    }

    /// Delete a session with its feed.
    pub fn session_delete(&self, session: &str) -> ServiceResult<()> {
        self.call(Call::SessionDelete { session: session.into() }).map(drop)
    }

    /// A session's feed after `after_seq`.
    pub fn session_events(
        &self,
        session: &str,
        after_seq: Option<u64>,
        limit: usize,
    ) -> ServiceResult<Vec<SessionEvent>> {
        self.call_as(Call::SessionEvents { session: session.into(), after_seq, limit })
    }

    /// Read files dropped on the panel, within a message's limits.
    pub fn agent_read_files(&self, paths: &[PathBuf]) -> ServiceResult<Vec<MessageFile>> {
        Ok(read_files(paths)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_files_are_read_within_the_limits() {
        let dir = tempfile::tempdir().unwrap();
        let small = dir.path().join("notes 137.txt");
        std::fs::write(&small, b"net 137 days").unwrap();
        let files = read_files(std::slice::from_ref(&small)).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].name.as_str(), files[0].mime_type.as_str()), ("notes 137.txt", ""));
        assert_eq!(files[0].bytes().unwrap(), b"net 137 days");

        let sized = |name: &str, bytes| {
            let path = dir.path().join(name);
            std::fs::File::create(&path).unwrap().set_len(bytes).unwrap();
            path
        };
        let big = sized("big.bin", MAX_ATTACHMENT_BYTES + 1);
        assert_eq!(read_files(&[big]).unwrap_err(), "big.bin is over 10 MiB");
        let full = sized("full.bin", MAX_ATTACHMENT_BYTES);
        assert_eq!(
            read_files(&[full.clone(), full, small.clone()]).unwrap_err(),
            "the attachments of a message may be 20 MiB together at most"
        );
        assert!(read_files(&[dir.path().into()]).unwrap_err().ends_with("is not a file"));
        assert!(read_files(&[dir.path().join("gone")]).unwrap_err().starts_with("gone: "));
        assert!(read_files(&vec![small; 11]).unwrap_err().contains("at most 10"));
    }

    #[test]
    fn a_pasted_picture_is_a_png_file_within_the_limit() {
        let file = pasted_picture(&[137, 80, 78, 71]).unwrap();
        assert_eq!((file.name.as_str(), file.mime_type.as_str()), ("pasted-image.png", "image/png"));
        assert_eq!(file.bytes().unwrap(), [137, 80, 78, 71]);
        let big = vec![0; MAX_ATTACHMENT_BYTES as usize + 1];
        assert_eq!(pasted_picture(&big).unwrap_err().message, "the picture on the clipboard is over 10 MiB");
    }
}
