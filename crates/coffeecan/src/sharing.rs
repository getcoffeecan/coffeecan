//! Who the spreadsheet is shared with, and sharing it from the app.
//!
//! The spreadsheet is a file in the user's own Drive, and sharing it is
//! Drive's: the app adds a person as a viewer or an editor, Google sends
//! the invitation in the user's name, and the person opens it in their own
//! copy of the app ("Open one shared with you"). The permission the app has
//! (drive.file) covers this for the files it made. Only people are added:
//! never "anyone with the link".

use crate::error::{Error, Result};
use crate::{sample, Engine};
use serde_json::Value;

/// What somebody may do with the spreadsheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ShareRole {
    Owner,
    /// May change it: holdings added on their device appear on the owner's.
    Editor,
    /// May read it. The app shows it and writes nothing.
    Viewer,
}

/// One entry in the list of who has access.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SharedWith {
    /// Drive's id for the entry, by which it is changed or removed.
    pub id: String,
    /// Empty for an entry that is not a person.
    pub email: String,
    /// The person's name as Google has it, or what the entry is ("Anyone
    /// with the link"), where it is not a person.
    pub name: String,
    pub role: ShareRole,
    /// Whether this is the user signed in.
    pub me: bool,
    /// False for a link or a whole organisation, set up in Google Sheets:
    /// it can be removed here, not made.
    pub person: bool,
}

/// Who has access, and whether the user may change that.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Sharing {
    pub people: Vec<SharedWith>,
    /// False for somebody the spreadsheet was shared with as a viewer, and
    /// for an editor where the owner keeps sharing to themselves.
    pub can_share: bool,
}

fn people(answer: &Value) -> Vec<SharedWith> {
    let mut out: Vec<SharedWith> = answer["permissions"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .filter(|p| !p["deleted"].as_bool().unwrap_or(false))
        .map(|p| {
            let text = |key: &str| p[key].as_str().unwrap_or("").to_string();
            let kind = text("type");
            let person = kind == "user" || kind == "group";
            SharedWith {
                id: text("id"),
                email: text("emailAddress"),
                name: match kind.as_str() {
                    "anyone" => "Anyone with the link".to_string(),
                    "domain" => format!("Everyone at {}", text("domain")),
                    _ => text("displayName"),
                },
                role: match text("role").as_str() {
                    "owner" | "organizer" => ShareRole::Owner,
                    "writer" | "fileOrganizer" => ShareRole::Editor,
                    _ => ShareRole::Viewer,
                },
                me: false,
                person,
            }
        })
        .collect();
    // The owner first, then editors, then viewers, each by name.
    out.sort_by_key(|p| {
        (
            match p.role {
                ShareRole::Owner => 0,
                ShareRole::Editor => 1,
                ShareRole::Viewer => 2,
            },
            p.email.to_lowercase(),
        )
    });
    out
}

/// Whether a text could be somebody's address: Google decides the rest.
fn plausible(email: &str) -> bool {
    let mut parts = email.split('@');
    let (Some(name), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !name.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !email.chars().any(char::is_whitespace)
}

/// What Google said when it would not share, in words for the user. A
/// refusal here is about this one request: it must never read as the
/// spreadsheet being lost.
fn refused(error: Error) -> Error {
    let said = |message: &str| {
        let lower = message.to_lowercase();
        if lower.contains("no google account") {
            "That address has no Google account. Ask for the one they sign in to Google with."
                .to_string()
        } else if lower.contains("invalid") && lower.contains("email") {
            "Google does not take that for an email address.".to_string()
        } else if lower.contains("policy")
            || lower.contains("outside")
            || lower.contains("not allowed")
            || lower.contains("cannot be shared")
        {
            "Your Google account's organisation does not allow sharing with that address."
                .to_string()
        } else if lower.contains("owner") {
            "Only the spreadsheet's owner can do that.".to_string()
        } else if lower.contains("insufficient") || lower.contains("permission") {
            "Google did not let the app change who this spreadsheet is shared with. You can still share it from Google Sheets.".to_string()
        } else {
            format!("Google would not do that: {message}")
        }
    };
    match error {
        Error::AccessLost(message) | Error::Google { message, .. } => {
            Error::InvalidInput(said(&message))
        }
        other => other,
    }
}

impl Engine {
    /// Who the spreadsheet is shared with. Somebody who may only view it
    /// is told so and shown nobody, which is all Google tells them.
    pub fn sharing(&self, spreadsheet_id: &str) -> Result<Sharing> {
        if spreadsheet_id == sample::SAMPLE_ID {
            return Ok(Sharing {
                people: Vec::new(),
                can_share: false,
            });
        }
        let about = self.google.sharing_of(spreadsheet_id)?;
        let can_share = about["capabilities"]["canShare"].as_bool().unwrap_or(false);
        let mine = about["owners"]
            .as_array()
            .filter(|_| about["ownedByMe"].as_bool().unwrap_or(false))
            .and_then(|owners| owners.first())
            .and_then(|owner| owner["permissionId"].as_str())
            .unwrap_or("")
            .to_string();
        let mut list = match self.google.permissions(spreadsheet_id) {
            Ok(answer) => people(&answer),
            // A viewer may not see the list.
            Err(Error::AccessLost(_)) => Vec::new(),
            Err(other) => return Err(other),
        };
        for entry in &mut list {
            entry.me = !mine.is_empty() && entry.id == mine;
        }
        Ok(Sharing {
            people: list,
            can_share,
        })
    }

    /// Shares the spreadsheet with a person. Google sends them an email in
    /// the user's name, with `note` in it. Somebody it is already shared
    /// with is given the new role instead.
    pub fn share(
        &self,
        spreadsheet_id: &str,
        email: &str,
        role: ShareRole,
        note: &str,
    ) -> Result<Sharing> {
        let email = email.trim();
        if spreadsheet_id == sample::SAMPLE_ID {
            return Err(Error::ViewOnly);
        }
        if !plausible(email) {
            return Err(Error::InvalidInput(
                "That does not look like an email address.".to_string(),
            ));
        }
        let role = match role {
            ShareRole::Editor => "writer",
            ShareRole::Viewer => "reader",
            ShareRole::Owner => {
                return Err(Error::InvalidInput(
                    "A spreadsheet is handed to a new owner in Google Sheets.".to_string(),
                ))
            }
        };
        self.google
            .add_permission(spreadsheet_id, email, role, note.trim())
            .map_err(refused)?;
        self.sharing(spreadsheet_id)
    }

    /// Makes somebody a viewer or an editor.
    pub fn set_share_role(
        &self,
        spreadsheet_id: &str,
        entry_id: &str,
        role: ShareRole,
    ) -> Result<Sharing> {
        let role = match role {
            ShareRole::Editor => "writer",
            ShareRole::Viewer => "reader",
            ShareRole::Owner => {
                return Err(Error::InvalidInput(
                    "A spreadsheet is handed to a new owner in Google Sheets.".to_string(),
                ))
            }
        };
        self.google
            .set_permission(spreadsheet_id, entry_id, role)
            .map_err(refused)?;
        self.sharing(spreadsheet_id)
    }

    /// Stops sharing with somebody. One already gone is no error.
    pub fn unshare(&self, spreadsheet_id: &str, entry_id: &str) -> Result<Sharing> {
        match self.google.remove_permission(spreadsheet_id, entry_id) {
            Ok(_) | Err(Error::SheetGone) => {}
            Err(other) => return Err(refused(other)),
        }
        self.sharing(spreadsheet_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::google::testing::{client, FakeTransport};
    use crate::transport::Method;
    use std::sync::Arc;

    const ABOUT: &str =
        r#"{"capabilities":{"canShare":true},"ownedByMe":true,"owners":[{"permissionId":"p1"}]}"#;
    const LIST: &str = r#"{"permissions":[
        {"id":"p3","type":"user","role":"reader","emailAddress":"zed@example.com","displayName":"Zed"},
        {"id":"p2","type":"user","role":"writer","emailAddress":"amy@example.com","displayName":"Amy"},
        {"id":"p1","type":"user","role":"owner","emailAddress":"me@example.com","displayName":"Me"},
        {"id":"anyoneWithLink","type":"anyone","role":"reader"}]}"#;

    #[test]
    fn the_list_has_the_owner_first_and_says_which_is_the_user() {
        let fake = Arc::new(FakeTransport::default());
        let engine = Engine::with_google(client(&fake));
        fake.push(200, ABOUT);
        fake.push(200, LIST);
        let sharing = engine.sharing("s1").unwrap();
        assert!(sharing.can_share);
        let who: Vec<(&str, ShareRole, bool)> = sharing
            .people
            .iter()
            .map(|p| (p.name.as_str(), p.role, p.me))
            .collect();
        assert_eq!(
            who,
            vec![
                ("Me", ShareRole::Owner, true),
                ("Amy", ShareRole::Editor, false),
                ("Anyone with the link", ShareRole::Viewer, false),
                ("Zed", ShareRole::Viewer, false),
            ]
        );
        assert!(!sharing.people[2].person);
    }

    #[test]
    fn sharing_asks_google_to_add_the_person_with_the_note() {
        let fake = Arc::new(FakeTransport::default());
        let engine = Engine::with_google(client(&fake));
        fake.push(200, r#"{"id":"p9"}"#);
        fake.push(200, ABOUT);
        fake.push(200, LIST);
        engine
            .share(
                "s1",
                " amy@example.com ",
                ShareRole::Viewer,
                "Open it in the app",
            )
            .unwrap();
        let sent = fake.sent();
        assert_eq!(sent[0].method, Method::Post);
        assert!(sent[0].url.contains("/files/s1/permissions?"));
        assert!(sent[0].url.contains("sendNotificationEmail=true"));
        assert!(sent[0]
            .url
            .contains("emailMessage=Open%20it%20in%20the%20app"));
        let body: Value = serde_json::from_str(sent[0].body.as_deref().unwrap()).unwrap();
        assert_eq!(body["type"], "user");
        assert_eq!(body["role"], "reader");
        assert_eq!(body["emailAddress"], "amy@example.com");
    }

    #[test]
    fn what_is_no_address_is_not_sent() {
        let fake = Arc::new(FakeTransport::default());
        let engine = Engine::with_google(client(&fake));
        for text in [
            "",
            "amy",
            "amy@",
            "@example.com",
            "a b@example.com",
            "amy@example",
        ] {
            assert!(matches!(
                engine.share("s1", text, ShareRole::Viewer, ""),
                Err(Error::InvalidInput(_))
            ));
        }
        assert!(fake.sent().is_empty());
    }

    #[test]
    fn a_refusal_to_share_never_reads_as_the_spreadsheet_lost() {
        let fake = Arc::new(FakeTransport::default());
        let engine = Engine::with_google(client(&fake));
        fake.push(403, r#"{"error":{"code":403,"message":"Sharing outside the organisation is not allowed by policy."}}"#);
        let refused = engine.share("s1", "amy@example.com", ShareRole::Editor, "");
        assert!(matches!(refused, Err(Error::InvalidInput(ref m)) if m.contains("does not allow")));
    }

    #[test]
    fn removing_and_changing_go_by_the_entry() {
        let fake = Arc::new(FakeTransport::default());
        let engine = Engine::with_google(client(&fake));
        fake.push(204, "");
        fake.push(200, ABOUT);
        fake.push(200, LIST);
        engine.unshare("s1", "p3").unwrap();
        fake.push(200, r#"{"id":"p2"}"#);
        fake.push(200, ABOUT);
        fake.push(200, LIST);
        engine
            .set_share_role("s1", "p2", ShareRole::Viewer)
            .unwrap();
        let sent = fake.sent();
        assert_eq!(sent[0].method, Method::Delete);
        assert!(sent[0].url.ends_with("/files/s1/permissions/p3"));
        assert_eq!(sent[3].method, Method::Patch);
        assert!(sent[3].url.contains("/files/s1/permissions/p2"));
        // Somebody already gone is no error.
        fake.push(
            404,
            r#"{"error":{"code":404,"message":"Permission not found"}}"#,
        );
        fake.push(200, ABOUT);
        fake.push(200, LIST);
        assert!(engine.unshare("s1", "p3").is_ok());
    }

    #[test]
    fn a_viewer_sees_nobody_and_cannot_share() {
        let fake = Arc::new(FakeTransport::default());
        let engine = Engine::with_google(client(&fake));
        fake.push(
            200,
            r#"{"capabilities":{"canShare":false},"ownedByMe":false}"#,
        );
        fake.push(403, r#"{"error":{"code":403,"message":"The user does not have sufficient permissions for this file."}}"#);
        let sharing = engine.sharing("s1").unwrap();
        assert!(!sharing.can_share && sharing.people.is_empty());
    }
}
