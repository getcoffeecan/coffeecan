//! Google sign-in for the CLI: OAuth for installed apps with PKCE and a
//! loopback redirect (RFC 8252). The apps do this natively and keep tokens in
//! the keychain; the CLI keeps them in a file readable only by the user.
//!
//! Supply your own OAuth client: download a "Desktop app" client JSON from
//! Google Cloud and save it as `~/.config/coffee-can/credentials.json`.

use base64::Engine as _;
use coffeecan::{Error, Result, TokenProvider};
use serde_json::{json, Value};
use sha2::Digest;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
const TOKEN_FILE: &str = "token.json";

pub fn config_path(name: &str) -> PathBuf {
    let home = std::env::var("HOME").expect("HOME is set");
    PathBuf::from(home).join(".config/coffee-can").join(name)
}

pub fn load_json(name: &str) -> std::result::Result<Value, String> {
    let path = config_path(name);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn save_json(name: &str, value: &Value) -> std::result::Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = config_path(name);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(serde_json::to_string_pretty(value).unwrap().as_bytes())
        .map_err(|e| e.to_string())
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn client() -> std::result::Result<Value, String> {
    let file = load_json("credentials.json")?;
    match &file["installed"] {
        Value::Null => Err("credentials.json is not a Desktop app OAuth client".into()),
        installed => Ok(installed.clone()),
    }
}

fn url_safe(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn random() -> String {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).expect("system randomness");
    url_safe(&bytes)
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (bytes[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                i += 1;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn token_request(client: &Value, form: &[(&str, &str)]) -> std::result::Result<Value, String> {
    let uri = client["token_uri"]
        .as_str()
        .ok_or("credentials.json has no token_uri")?;
    match ureq::post(uri).send_form(form) {
        Ok(resp) => resp.into_json().map_err(|e| e.to_string()),
        Err(ureq::Error::Status(code, resp)) => Err(format!(
            "token endpoint returned {code}: {}",
            resp.into_string().unwrap_or_default()
        )),
        Err(e) => Err(e.to_string()),
    }
}

/// Opens the browser, waits for Google's redirect and stores the tokens.
pub fn sign_in() -> std::result::Result<(), String> {
    let client = client()?;
    let field = |k: &str| {
        client[k]
            .as_str()
            .ok_or(format!("credentials.json has no {k}"))
    };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}");
    let verifier = random();
    let challenge = url_safe(&sha2::Sha256::digest(verifier.as_bytes()));
    let state = random();
    let url = format!(
        "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={challenge}\
         &code_challenge_method=S256&state={state}&access_type=offline&prompt=consent",
        field("auth_uri")?,
        encode(field("client_id")?),
        encode(&redirect),
        encode(SCOPE),
    );
    println!("Opening the browser for Google sign-in. If nothing opens, visit:\n{url}\n");
    let _ = std::process::Command::new("open").arg(&url).status();

    let (mut stream, _) = listener.accept().map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(&stream)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    let query = line
        .split_whitespace()
        .nth(1)
        .and_then(|path| path.split_once('?'))
        .map(|(_, q)| q)
        .unwrap_or("");
    let param = |name: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(k, _)| *k == name)
            .map(|(_, v)| decode(v))
    };
    let code = param("code").filter(|_| param("state").as_deref() == Some(state.as_str()));
    let page = if code.is_some() {
        "Signed in. You can close this tab."
    } else {
        "Sign-in failed. See the terminal."
    };
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\n{page}"
    );
    let code = code.ok_or_else(|| {
        format!(
            "sign-in was not completed: {}",
            param("error").unwrap_or_default()
        )
    })?;

    let tokens = token_request(
        &client,
        &[
            ("code", &code),
            ("client_id", field("client_id")?),
            ("client_secret", field("client_secret")?),
            ("redirect_uri", &redirect),
            ("grant_type", "authorization_code"),
            ("code_verifier", &verifier),
        ],
    )?;
    save_json(
        TOKEN_FILE,
        &json!({
            "access_token": tokens["access_token"],
            "refresh_token": tokens["refresh_token"],
            "expires_at": now() + tokens["expires_in"].as_i64().unwrap_or(0),
        }),
    )?;
    println!(
        "Signed in. Granted scope: {}",
        tokens["scope"].as_str().unwrap_or("?")
    );
    Ok(())
}

/// Hands the core access tokens from the token file, refreshing when needed.
pub struct FileTokens;

impl TokenProvider for FileTokens {
    fn access_token(&self) -> Result<String> {
        let auth = |message: String| Error::Auth(message);
        let mut stored = load_json(TOKEN_FILE)
            .map_err(|_| auth("not signed in; run `coffeecan auth`".into()))?;
        if stored["expires_at"].as_i64().unwrap_or(0) < now() + 60 {
            let client = client().map_err(auth)?;
            let refreshed = token_request(
                &client,
                &[
                    (
                        "client_id",
                        client["client_id"].as_str().unwrap_or_default(),
                    ),
                    (
                        "client_secret",
                        client["client_secret"].as_str().unwrap_or_default(),
                    ),
                    (
                        "refresh_token",
                        stored["refresh_token"].as_str().unwrap_or_default(),
                    ),
                    ("grant_type", "refresh_token"),
                ],
            )
            .map_err(|e| auth(format!("{e}; run `coffeecan auth`")))?;
            stored["access_token"] = refreshed["access_token"].clone();
            stored["expires_at"] = json!(now() + refreshed["expires_in"].as_i64().unwrap_or(0));
            save_json(TOKEN_FILE, &stored).map_err(Error::Unexpected)?;
        }
        stored["access_token"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| auth("token file has no access token".into()))
    }
}
