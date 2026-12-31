use cerbo_core::rpc::RpcError;
use serde_json::Value;
use std::fmt;

/// Why a service call failed. `code` is one of `cerbo_core::rpc::CODE_*` or a
/// code named by the method; `message` is shown to the person.
#[derive(Debug, Clone, PartialEq)]
pub struct ServiceError {
    pub code: String,
    pub message: String,
    /// What the window needs to act on it (the SSH host key to ask about, the
    /// key file whose passphrase is needed).
    pub data: Option<Value>,
}

pub type ServiceResult<T> = Result<T, ServiceError>;

impl ServiceError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into(), data: None }
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(cerbo_core::rpc::CODE_FAILED, message)
    }

    pub fn is(&self, code: &str) -> bool {
        self.code == code
    }
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ServiceError {}

impl From<String> for ServiceError {
    fn from(message: String) -> Self {
        Self::failed(message)
    }
}

impl From<&str> for ServiceError {
    fn from(message: &str) -> Self {
        Self::failed(message)
    }
}

impl From<RpcError> for ServiceError {
    fn from(e: RpcError) -> Self {
        Self { code: e.code, message: e.message, data: e.data }
    }
}

/// Why the index gave no answer. Links, search, similar notes and SPARQL
/// show a different text for each (inventory `knowledge.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexError {
    /// The first build is still running; `AppEvent::IndexReady` follows.
    Building,
    /// Another process holds the index.
    Busy,
    /// No page has embeddings yet.
    NoEmbeddings,
    /// A newer question of the same kind took this one's place: show nothing.
    Superseded,
    ModelUnavailable {
        message: String,
    },
    ReadOnlyQuery {
        message: String,
    },
    QuerySyntax {
        message: String,
    },
    QueryEvaluation {
        message: String,
    },
    NotFound {
        message: String,
    },
    Unavailable {
        message: String,
    },
}

impl fmt::Display for IndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Building => f.write_str("the index is being built"),
            Self::Busy => f.write_str("another process is using the index"),
            Self::NoEmbeddings => f.write_str("no page has embeddings yet"),
            Self::Superseded => f.write_str("a newer question took its place"),
            Self::ModelUnavailable { message }
            | Self::ReadOnlyQuery { message }
            | Self::QuerySyntax { message }
            | Self::QueryEvaluation { message }
            | Self::NotFound { message }
            | Self::Unavailable { message } => f.write_str(message),
        }
    }
}

impl std::error::Error for IndexError {}

impl From<ServiceError> for IndexError {
    fn from(e: ServiceError) -> Self {
        Self::Unavailable { message: e.message }
    }
}
