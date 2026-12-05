//! Thin client for the parts of the Sheets and Drive REST APIs the core uses.

use crate::error::{Error, Result};
use crate::transport::{Method, Request, Transport};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

const SHEETS: &str = "https://sheets.googleapis.com/v4/spreadsheets";
const DRIVE_FILES: &str = "https://www.googleapis.com/drive/v3/files";
const RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

/// Implemented by the host app, which owns sign-in, refresh and the keychain.
pub trait TokenProvider: Send + Sync {
    /// A currently valid OAuth access token.
    fn access_token(&self) -> Result<String>;
}

#[derive(Clone)]
pub struct Google {
    transport: Arc<dyn Transport>,
    tokens: Arc<dyn TokenProvider>,
    sleep: Arc<dyn Fn(Duration) + Send + Sync>,
}

impl Google {
    pub fn new(transport: Arc<dyn Transport>, tokens: Arc<dyn TokenProvider>) -> Self {
        Self {
            transport,
            tokens,
            sleep: Arc::new(std::thread::sleep),
        }
    }

    /// Replaces the back-off sleep, so tests do not wait.
    pub fn with_sleep(mut self, sleep: Arc<dyn Fn(Duration) + Send + Sync>) -> Self {
        self.sleep = sleep;
        self
    }

    /// One API call with retries on throttling and server errors.
    pub fn call(&self, method: Method, url: &str, body: Option<&Value>) -> Result<Value> {
        let mut attempt = 0;
        loop {
            let request = Request {
                method,
                url: url.to_string(),
                bearer: self.tokens.access_token()?,
                body: body.map(Value::to_string),
            };
            let outcome = match self.transport.send(&request) {
                Ok(resp) => classify(resp.status, &resp.body),
                Err(e) => Outcome::Retry(Error::Network(e)),
            };
            match outcome {
                Outcome::Done(result) => return result,
                Outcome::Retry(error) => match RETRY_DELAYS.get(attempt) {
                    Some(delay) => (self.sleep)(*delay),
                    None => return Err(error),
                },
            }
            attempt += 1;
        }
    }

    pub fn create_spreadsheet(&self, body: &Value) -> Result<Value> {
        self.call(Method::Post, SHEETS, Some(body))
    }

    /// Applies structural requests atomically.
    pub fn batch_update(&self, spreadsheet_id: &str, requests: Vec<Value>) -> Result<Value> {
        let url = format!("{SHEETS}/{}:batchUpdate", encode(spreadsheet_id));
        self.call(Method::Post, &url, Some(&json!({ "requests": requests })))
    }

    /// Applies requests atomically and returns the given range as it stands
    /// afterwards, formulas already evaluated, in the shape `raw::parse` reads
    /// under `updatedSpreadsheet`.
    pub fn batch_update_returning(
        &self,
        spreadsheet_id: &str,
        requests: Vec<Value>,
        range: &str,
    ) -> Result<Value> {
        let url = format!(
            "{SHEETS}/{}:batchUpdate?fields={}",
            encode(spreadsheet_id),
            encode("updatedSpreadsheet(sheets(properties(sheetId,title,index,gridProperties(rowCount,columnCount)),data(rowData(values(userEnteredValue,effectiveValue)))))")
        );
        let body = json!({
            "requests": requests,
            "includeSpreadsheetInResponse": true,
            "responseIncludeGridData": true,
            "responseRanges": [range],
        });
        self.call(Method::Post, &url, Some(&body))
    }

    /// `spreadsheets.get` limited by a field mask and, optionally, A1 ranges.
    pub fn get_spreadsheet(
        &self,
        spreadsheet_id: &str,
        ranges: &[&str],
        fields: &str,
    ) -> Result<Value> {
        let mut url = format!(
            "{SHEETS}/{}?fields={}",
            encode(spreadsheet_id),
            encode(fields)
        );
        for range in ranges {
            url.push_str("&ranges=");
            url.push_str(&encode(range));
        }
        self.call(Method::Get, &url, None)
    }

    /// `spreadsheets.getByDataFilter`: grid data for whatever the filters select.
    pub fn get_by_data_filter(
        &self,
        spreadsheet_id: &str,
        body: &Value,
        fields: &str,
    ) -> Result<Value> {
        let url = format!(
            "{SHEETS}/{}:getByDataFilter?fields={}",
            encode(spreadsheet_id),
            encode(fields)
        );
        self.call(Method::Post, &url, Some(body))
    }

    /// Plain values of tabs selected by sheet id, each from a row on (zero is
    /// the first) and for so many rows: one compact array per row, dates as
    /// serial numbers. Used for the history tabs, which grow by thousands of
    /// rows a year and are read a part at a time.
    pub fn values_of_sheets_from(
        &self,
        spreadsheet_id: &str,
        sheets: &[(i64, usize)],
        rows: usize,
    ) -> Result<Value> {
        let url = format!(
            "{SHEETS}/{}/values:batchGetByDataFilter",
            encode(spreadsheet_id)
        );
        let filters: Vec<Value> = sheets
            .iter()
            .map(|(id, from)| {
                json!({"gridRange": {"sheetId": id, "startRowIndex": from, "endRowIndex": from + rows}})
            })
            .collect();
        let body = json!({
            "dataFilters": filters,
            "valueRenderOption": "UNFORMATTED_VALUE",
            "dateTimeRenderOption": "SERIAL_NUMBER",
        });
        self.call(Method::Post, &url, Some(&body))
    }

    /// Tags a Drive file so other devices can find it under drive.file.
    pub fn set_app_properties(&self, file_id: &str, properties: &Value) -> Result<Value> {
        let url = format!("{DRIVE_FILES}/{}?fields=id", encode(file_id));
        self.call(
            Method::Patch,
            &url,
            Some(&json!({ "appProperties": properties })),
        )
    }

    /// Files this app created that carry the given app property.
    pub fn list_files_with_property(&self, key: &str, value: &str) -> Result<Value> {
        let q =
            format!("appProperties has {{ key='{key}' and value='{value}' }} and trashed=false");
        let url = format!(
            "{DRIVE_FILES}?q={}&fields={}&orderBy={}&pageSize=100",
            encode(&q),
            encode("files(id,name,modifiedTime,webViewLink)"),
            encode("modifiedTime desc")
        );
        self.call(Method::Get, &url, None)
    }

    /// Whether the signed-in user may change this file, as Drive says. A file
    /// shared with them as a viewer or a commenter can only be read.
    pub fn can_edit(&self, file_id: &str) -> Result<bool> {
        let url = format!(
            "{DRIVE_FILES}/{}?fields={}",
            encode(file_id),
            encode("capabilities(canEdit)")
        );
        let answer = self.call(Method::Get, &url, None)?;
        Ok(answer["capabilities"]["canEdit"].as_bool().unwrap_or(true))
    }

    /// Whether the user may share this file, and which entry of its
    /// sharing is their own.
    pub fn sharing_of(&self, file_id: &str) -> Result<Value> {
        let url = format!(
            "{DRIVE_FILES}/{}?fields={}",
            encode(file_id),
            encode("capabilities(canShare),ownedByMe,owners(permissionId)")
        );
        self.call(Method::Get, &url, None)
    }

    /// Everybody the file is shared with.
    pub fn permissions(&self, file_id: &str) -> Result<Value> {
        let url = format!(
            "{DRIVE_FILES}/{}/permissions?pageSize=100&fields={}",
            encode(file_id),
            encode("permissions(id,type,role,emailAddress,displayName,domain,deleted)")
        );
        self.call(Method::Get, &url, None)
    }

    /// Shares the file with one person; Google writes to them, with `note`
    /// in its email where there is one.
    pub fn add_permission(
        &self,
        file_id: &str,
        email: &str,
        role: &str,
        note: &str,
    ) -> Result<Value> {
        let mut url = format!(
            "{DRIVE_FILES}/{}/permissions?sendNotificationEmail=true&fields=id",
            encode(file_id)
        );
        if !note.is_empty() {
            url.push_str(&format!("&emailMessage={}", encode(note)));
        }
        self.call(
            Method::Post,
            &url,
            Some(&json!({ "type": "user", "role": role, "emailAddress": email })),
        )
    }

    pub fn set_permission(&self, file_id: &str, permission_id: &str, role: &str) -> Result<Value> {
        let url = format!(
            "{DRIVE_FILES}/{}/permissions/{}?fields=id",
            encode(file_id),
            encode(permission_id)
        );
        self.call(Method::Patch, &url, Some(&json!({ "role": role })))
    }

    pub fn remove_permission(&self, file_id: &str, permission_id: &str) -> Result<Value> {
        let url = format!(
            "{DRIVE_FILES}/{}/permissions/{}",
            encode(file_id),
            encode(permission_id)
        );
        self.call(Method::Delete, &url, None)
    }

    pub fn trash_file(&self, file_id: &str) -> Result<Value> {
        let url = format!("{DRIVE_FILES}/{}?fields=id", encode(file_id));
        self.call(Method::Patch, &url, Some(&json!({ "trashed": true })))
    }
}

enum Outcome {
    Done(Result<Value>),
    Retry(Error),
}

fn classify(status: u16, body: &str) -> Outcome {
    if (200..300).contains(&status) {
        let parsed = if body.trim().is_empty() {
            Ok(Value::Null)
        } else {
            serde_json::from_str(body)
        };
        return Outcome::Done(parsed.map_err(|e| Error::Unexpected(format!("invalid JSON: {e}"))));
    }
    let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let message = parsed["error"]["message"]
        .as_str()
        .unwrap_or(body)
        .to_string();
    let reason = parsed["error"]["status"].as_str().unwrap_or("");
    let throttled = status == 429
        || reason == "RESOURCE_EXHAUSTED"
        || message.contains("rateLimitExceeded")
        || message.contains("Quota exceeded");
    match status {
        _ if throttled => Outcome::Retry(Error::RateLimited),
        500..=599 => Outcome::Retry(Error::Google { status, message }),
        401 => Outcome::Done(Err(Error::Auth(message))),
        403 => Outcome::Done(Err(Error::AccessLost(message))),
        404 => Outcome::Done(Err(Error::SheetGone)),
        _ => Outcome::Done(Err(Error::Google { status, message })),
    }
}

/// Percent-encodes everything outside the RFC 3986 unreserved set.
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::transport::Response;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// Replays queued responses and records every request.
    #[derive(Default)]
    pub struct FakeTransport {
        pub responses: Mutex<VecDeque<std::result::Result<Response, String>>>,
        pub requests: Mutex<Vec<Request>>,
        /// Lets a test build a response from the request it answers, for
        /// values the engine picks at random (a scratch tab's title).
        pub rewrite: Mutex<Option<Rewrite>>,
    }

    pub type Rewrite = Box<dyn Fn(&Request, &str) -> String + Send>;

    impl FakeTransport {
        pub fn push(&self, status: u16, body: &str) {
            self.responses.lock().unwrap().push_back(Ok(Response {
                status,
                body: body.to_string(),
            }));
        }
        pub fn push_failure(&self, message: &str) {
            self.responses
                .lock()
                .unwrap()
                .push_back(Err(message.to_string()));
        }
        pub fn sent(&self) -> Vec<Request> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl Transport for FakeTransport {
        fn send(&self, request: &Request) -> std::result::Result<Response, String> {
            self.requests.lock().unwrap().push(request.clone());
            let next = self
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .expect("no response queued for request");
            match (next, self.rewrite.lock().unwrap().as_ref()) {
                (Ok(response), Some(rewrite)) => Ok(Response {
                    status: response.status,
                    body: rewrite(request, &response.body),
                }),
                (other, _) => other,
            }
        }
    }

    pub struct FixedToken;
    impl TokenProvider for FixedToken {
        fn access_token(&self) -> Result<String> {
            Ok("test-token".into())
        }
    }

    pub fn client(fake: &Arc<FakeTransport>) -> Google {
        Google::new(fake.clone(), Arc::new(FixedToken)).with_sleep(Arc::new(|_| {}))
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    const THROTTLED: &str = r#"{"error":{"code":429,"message":"Quota exceeded for quota metric 'Read requests'","status":"RESOURCE_EXHAUSTED"}}"#;

    #[test]
    fn sends_bearer_token_and_json_body() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, r#"{"spreadsheetId":"abc"}"#);
        let made = client(&fake)
            .create_spreadsheet(&json!({"properties": {"title": "T"}}))
            .unwrap();
        assert_eq!(made["spreadsheetId"], "abc");
        let sent = fake.sent();
        assert_eq!(sent[0].method, Method::Post);
        assert_eq!(sent[0].bearer, "test-token");
        assert_eq!(
            sent[0].body.as_deref(),
            Some(r#"{"properties":{"title":"T"}}"#)
        );
    }

    #[test]
    fn retries_throttling_then_succeeds() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(429, THROTTLED);
        fake.push(503, "upstream unavailable");
        fake.push_failure("connection reset");
        fake.push(200, "{}");
        assert!(client(&fake).batch_update("id", vec![]).is_ok());
        assert_eq!(fake.sent().len(), 4);
    }

    #[test]
    fn gives_up_after_three_retries() {
        let fake = Arc::new(FakeTransport::default());
        for _ in 0..4 {
            fake.push(429, THROTTLED);
        }
        assert_eq!(
            client(&fake).batch_update("id", vec![]),
            Err(Error::RateLimited)
        );
        assert_eq!(fake.sent().len(), 4);
    }

    #[test]
    fn maps_statuses_without_retrying() {
        let cases = [
            (401, Error::Auth("Invalid Credentials".into())),
            (
                403,
                Error::AccessLost("The caller does not have permission".into()),
            ),
            (404, Error::SheetGone),
            (
                400,
                Error::Google {
                    status: 400,
                    message: "Invalid requests[0]".into(),
                },
            ),
        ];
        for (status, expected) in cases {
            let message = match &expected {
                Error::Auth(m) | Error::AccessLost(m) => m.clone(),
                Error::Google { message, .. } => message.clone(),
                _ => "Requested entity was not found.".into(),
            };
            let fake = Arc::new(FakeTransport::default());
            fake.push(
                status,
                &json!({"error": {"code": status, "message": message}}).to_string(),
            );
            assert_eq!(
                client(&fake).get_spreadsheet("id", &[], "sheets"),
                Err(expected)
            );
            assert_eq!(fake.sent().len(), 1);
        }
    }

    #[test]
    fn encodes_ranges_and_field_masks() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, "{}");
        client(&fake)
            .get_spreadsheet("id", &["'My Tab'!A1:B2"], "sheets(properties,data)")
            .unwrap();
        assert_eq!(
            fake.sent()[0].url,
            "https://sheets.googleapis.com/v4/spreadsheets/id?fields=sheets%28properties%2Cdata%29&ranges=%27My%20Tab%27%21A1%3AB2"
        );
    }
}
