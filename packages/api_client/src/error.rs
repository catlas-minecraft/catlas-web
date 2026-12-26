#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("Invalid base URL: {0}")]
    InvalidUrl(#[from] url::ParseError),
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("{status} {path}: {message}")]
    Http {
        status: u16,
        path: String,
        message: String,
        offline: bool,
    },
    #[error("{path}: {source}")]
    Decode {
        path: String,
        #[source]
        source: serde_json::Error,
    },
}

impl ApiError {
    pub const fn status(&self) -> Option<u16> {
        match self {
            Self::Http { status, .. } => Some(*status),
            _ => None,
        }
    }

    pub const fn is_offline(&self) -> bool {
        matches!(self, Self::Http { offline: true, .. })
    }

    pub const fn is_not_found(&self) -> bool {
        matches!(self, Self::Http { status: 404, .. })
    }
}
