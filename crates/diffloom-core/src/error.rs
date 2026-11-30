use std::fmt;

/// Machine-readable error taxonomy for the public core API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    InvalidPatch,
    InvalidInput,
    ResourceLimitExceeded,
    CompatibilityError,
    UnsupportedOperation,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::InvalidPatch => "invalid patch",
            Self::InvalidInput => "invalid input",
            Self::ResourceLimitExceeded => "resource limit exceeded",
            Self::CompatibilityError => "compatibility error",
            Self::UnsupportedOperation => "unsupported operation",
        };
        write!(f, "{name}")
    }
}

impl std::error::Error for ErrorKind {}

/// Structured core error carrying a machine-readable [`ErrorKind`] and context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreError {
    pub kind: ErrorKind,
    pub message: String,
}

impl CoreError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind, self.message)
    }
}

impl std::error::Error for CoreError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidDmpOperation(pub i8);

impl fmt::Display for InvalidDmpOperation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid Diff Match Patch operation {}", self.0)
    }
}

impl std::error::Error for InvalidDmpOperation {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchParseError {
    InvalidHeader(String),
    InvalidDiffLine(String),
    InvalidPercentEncoding,
    InvalidLength,
    LimitExceeded,
}

impl PatchParseError {
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::LimitExceeded => ErrorKind::ResourceLimitExceeded,
            _ => ErrorKind::InvalidPatch,
        }
    }
}

impl fmt::Display for PatchParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHeader(value) => write!(f, "invalid patch header: {value}"),
            Self::InvalidDiffLine(value) => write!(f, "invalid patch diff line: {value}"),
            Self::InvalidPercentEncoding => write!(f, "invalid percent encoding"),
            Self::InvalidLength => write!(f, "patch length does not match encoded content"),
            Self::LimitExceeded => write!(f, "patch input exceeded configured resource limits"),
        }
    }
}

impl std::error::Error for PatchParseError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchApplyError {
    SearchLimit,
    Cancelled,
}

impl PatchApplyError {
    pub fn kind(&self) -> ErrorKind {
        ErrorKind::ResourceLimitExceeded
    }
}

impl fmt::Display for PatchApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SearchLimit => write!(f, "patch matching exceeded configured work budget"),
            Self::Cancelled => write!(f, "patch application cancelled"),
        }
    }
}

impl std::error::Error for PatchApplyError {}
