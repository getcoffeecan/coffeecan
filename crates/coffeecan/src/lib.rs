//! Coffee Can core.
//!
//! The user's own Google Sheet is the database. This crate knows the sheet's
//! layout, reads and writes it through the Sheets API, and computes what the
//! apps display. It holds no data of its own and talks to no other server.

pub mod error;
pub mod google;
pub mod layout;
pub mod transport;

pub use error::{Error, Result};
pub use google::{Google, TokenProvider};

use serde_json::json;
use std::sync::Arc;

/// A spreadsheet this app created in the user's Drive.
#[derive(Debug, Clone, PartialEq)]
pub struct SpreadsheetRef {
    pub id: String,
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct CreateOptions {
    /// File name in Drive.
    pub title: String,
    /// ISO 4217 code every amount is shown in, such as `USD`.
    pub view_currency: String,
    /// IANA zone, such as `America/New_York`. Decides what "today" means.
    pub time_zone: String,
    /// Recorded in Settings as `created_with`.
    pub app_version: String,
}

/// Entry point for host apps and the CLI.
pub struct Engine {
    google: Google,
}

impl Engine {
    pub fn new(transport: Arc<dyn transport::Transport>, tokens: Arc<dyn TokenProvider>) -> Self {
        Self { google: Google::new(transport, tokens) }
    }

    pub fn with_google(google: Google) -> Self {
        Self { google }
    }

    /// Creates a new, empty Coffee Can spreadsheet in the user's Drive.
    ///
    /// If a later step fails, the half-built file is moved to the trash so the
    /// user is not left with a spreadsheet the app cannot use.
    pub fn create_spreadsheet(&self, options: &CreateOptions) -> Result<SpreadsheetRef> {
        let currency = options.view_currency.as_str();
        if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(Error::InvalidInput(format!("'{currency}' is not a three-letter currency code")));
        }
        if options.title.trim().is_empty() {
            return Err(Error::InvalidInput("the spreadsheet needs a title".into()));
        }

        let created = self.google.create_spreadsheet(&layout::create_body(&options.title, &options.time_zone))?;
        let id = created["spreadsheetId"]
            .as_str()
            .ok_or_else(|| Error::Unexpected("create returned no spreadsheetId".into()))?
            .to_string();

        let finish = || -> Result<()> {
            self.google.batch_update(&id, layout::setup_requests(currency, &options.app_version))?;
            self.google.set_app_properties(&id, &json!({layout::APP_PROPERTY_KEY: layout::APP_PROPERTY_VALUE}))?;
            Ok(())
        };
        if let Err(error) = finish() {
            let _ = self.google.trash_file(&id);
            return Err(error);
        }

        Ok(SpreadsheetRef {
            url: created["spreadsheetUrl"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("https://docs.google.com/spreadsheets/d/{id}/edit")),
            name: options.title.clone(),
            id,
        })
    }

    /// Coffee Can spreadsheets this app can open, most recently changed first.
    pub fn find_spreadsheets(&self) -> Result<Vec<SpreadsheetRef>> {
        let listed =
            self.google.list_files_with_property(layout::APP_PROPERTY_KEY, layout::APP_PROPERTY_VALUE)?;
        let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
        Ok(listed["files"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .map(|f| SpreadsheetRef { id: text(&f["id"]), name: text(&f["name"]), url: text(&f["webViewLink"]) })
            .collect())
    }

    /// Where the tabs and columns of a spreadsheet currently are.
    pub fn read_layout(&self, spreadsheet_id: &str) -> Result<layout::Layout> {
        let response = self.google.get_spreadsheet(spreadsheet_id, &[], layout::LAYOUT_FIELDS)?;
        Ok(layout::parse_layout(&response))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::google::testing::{client, FakeTransport};
    use crate::transport::Method;

    fn options(currency: &str) -> CreateOptions {
        CreateOptions {
            title: "Coffee Can".into(),
            view_currency: currency.into(),
            time_zone: "America/New_York".into(),
            app_version: "0.1.0".into(),
        }
    }

    #[test]
    fn create_builds_then_tags_the_file() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, r#"{"spreadsheetId":"s1","spreadsheetUrl":"https://docs.google.com/spreadsheets/d/s1/edit"}"#);
        fake.push(200, "{}");
        fake.push(200, r#"{"id":"s1"}"#);
        let made = Engine::with_google(client(&fake)).create_spreadsheet(&options("USD")).unwrap();
        assert_eq!(made.id, "s1");
        let sent = fake.sent();
        assert_eq!(sent.len(), 3);
        assert!(sent[1].url.ends_with("/s1:batchUpdate"));
        assert_eq!(sent[2].method, Method::Patch);
        assert_eq!(sent[2].body.as_deref(), Some(r#"{"appProperties":{"coffeecan":"1"}}"#));
    }

    #[test]
    fn create_trashes_the_file_when_setup_fails() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, r#"{"spreadsheetId":"s1"}"#);
        fake.push(400, r#"{"error":{"code":400,"message":"Invalid requests[3]"}}"#);
        fake.push(200, r#"{"id":"s1"}"#);
        let result = Engine::with_google(client(&fake)).create_spreadsheet(&options("USD"));
        assert_eq!(result, Err(Error::Google { status: 400, message: "Invalid requests[3]".into() }));
        let sent = fake.sent();
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[2].body.as_deref(), Some(r#"{"trashed":true}"#));
    }

    #[test]
    fn create_rejects_a_bad_currency_before_calling_google() {
        let fake = Arc::new(FakeTransport::default());
        for bad in ["usd", "US", "EURO", ""] {
            let result = Engine::with_google(client(&fake)).create_spreadsheet(&options(bad));
            assert!(matches!(result, Err(Error::InvalidInput(_))), "{bad}");
        }
        assert!(fake.sent().is_empty());
    }

    #[test]
    fn find_lists_tagged_files() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, r#"{"files":[{"id":"a","name":"Coffee Can","webViewLink":"https://x/a"}]}"#);
        let found = Engine::with_google(client(&fake)).find_spreadsheets().unwrap();
        assert_eq!(found, vec![SpreadsheetRef { id: "a".into(), name: "Coffee Can".into(), url: "https://x/a".into() }]);
        assert!(fake.sent()[0].url.contains("appProperties%20has"));
    }
}
