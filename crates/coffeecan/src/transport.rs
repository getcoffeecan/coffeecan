//! HTTP boundary. Everything above this trait is testable without a network.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub bearer: String,
    /// JSON body, already serialised.
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

/// Sends one request. `Err` means no HTTP response arrived at all; an HTTP
/// error status is an `Ok` response.
pub trait Transport: Send + Sync {
    fn send(&self, request: &Request) -> std::result::Result<Response, String>;
}

/// Blocking transport over ureq with rustls.
pub struct UreqTransport {
    agent: ureq::Agent,
}

impl UreqTransport {
    pub fn new() -> Self {
        // Google sends its answers compressed only to a client whose name
        // says "gzip" as well as its Accept-Encoding header (which ureq sets).
        let agent = ureq::AgentBuilder::new()
            .user_agent("coffee-can (gzip)")
            .timeout_connect(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(120))
            .build();
        Self { agent }
    }
}

impl Default for UreqTransport {
    fn default() -> Self {
        Self::new()
    }
}

/// The most that is read of one answer. A spreadsheet with years of history
/// answers with tens of megabytes; ureq's own `into_string` stops at ten.
const LARGEST_ANSWER: u64 = 1 << 30;

/// The whole body as text.
fn text(resp: ureq::Response) -> std::result::Result<String, String> {
    use std::io::Read;
    let mut body = String::new();
    resp.into_reader()
        .take(LARGEST_ANSWER)
        .read_to_string(&mut body)
        .map_err(|e| e.to_string())?;
    if body.len() as u64 >= LARGEST_ANSWER {
        return Err("the answer was too large to read".into());
    }
    Ok(body)
}

impl Transport for UreqTransport {
    fn send(&self, request: &Request) -> std::result::Result<Response, String> {
        let req = self
            .agent
            .request(request.method.as_str(), &request.url)
            .set("Authorization", &format!("Bearer {}", request.bearer));
        let result = match &request.body {
            Some(body) => req
                .set("Content-Type", "application/json")
                .send_string(body),
            None => req.call(),
        };
        match result {
            Ok(resp) => {
                let status = resp.status();
                let body = text(resp)?;
                Ok(Response { status, body })
            }
            Err(ureq::Error::Status(status, resp)) => Ok(Response {
                status,
                body: text(resp).unwrap_or_default(),
            }),
            Err(ureq::Error::Transport(t)) => Err(t.to_string()),
        }
    }
}
