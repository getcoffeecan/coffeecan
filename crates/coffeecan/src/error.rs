//! The one error type the host UI switches on.

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    /// The host must sign the user in again.
    #[error("sign-in required: {0}")]
    Auth(String),
    /// No answer from Google. Retrying later is reasonable.
    #[error("network error: {0}")]
    Network(String),
    /// The spreadsheet was deleted or never existed.
    #[error("spreadsheet not found")]
    SheetGone,
    /// The spreadsheet exists but this app may not open it.
    #[error("access to the spreadsheet was lost: {0}")]
    AccessLost(String),
    /// Google kept throttling after all retries.
    #[error("Google is rate limiting requests")]
    RateLimited,
    /// The spreadsheet was written by a newer version of the app.
    #[error("spreadsheet schema {found} is newer than this app supports ({supported})")]
    SchemaTooNew { found: u32, supported: u32 },
    /// Something only the user can decide, such as a missing Holdings tab.
    #[error("spreadsheet layout needs a decision: {0}")]
    LayoutNeedsDecision(String),
    /// Any other error response from Google.
    #[error("Google returned {status}: {message}")]
    Google { status: u16, message: String },
    /// The spreadsheet is shared with the user to view: it can be read, not changed.
    #[error("this spreadsheet is shared with you to view, not to edit")]
    ViewOnly,
    /// The caller passed a value the core cannot use.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// A response that did not have the shape the core expects.
    #[error("unexpected response: {0}")]
    Unexpected(String),
}

pub type Result<T> = std::result::Result<T, Error>;
