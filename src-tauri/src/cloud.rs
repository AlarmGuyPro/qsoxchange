//! Backups sent to the operator's own cloud storage: Microsoft OneDrive and Dropbox, with Google Drive to follow.
//!
//! Connecting signs in once in the browser (OAuth with PKCE, answered on a port of this computer's own), and what
//! comes back is kept in `cloud.json` beside the settings, readable only by you, and apart from the settings so that
//! saving them can't put back a sign-in the provider has since replaced. After each backup, the newest is uploaded to
//! QSOXchange's own folder in the account (under Apps, in each), if it isn't there already, and the oldest
//! there past the number kept are removed. Nothing is sent anywhere but the operator's own account.

use crate::backup::{self, BackupConfig};
use base64::Engine;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// QSOXchange's app registration with Microsoft (a public client: the ID isn't a secret).
const ONEDRIVE_CLIENT_ID: &str = "f5160a27-eb1f-4696-8660-6b8102b32489";
const MS_AUTH: &str = "https://login.microsoftonline.com/common/oauth2/v2.0";
const MS_SCOPE: &str = "Files.ReadWrite.AppFolder User.Read offline_access";
const GRAPH: &str = "https://graph.microsoft.com/v1.0";
/// QSOXchange's app with Dropbox (its app key; the sign-in uses PKCE, so no secret).
const DROPBOX_CLIENT_ID: &str = "8cf4g31ejia21qy";
/// Dropbox takes the browser back only to an address registered exactly, port and all.
const DROPBOX_PORT: u16 = 58283;
const DROPBOX_AUTH: &str = "https://www.dropbox.com/oauth2/authorize";
const DROPBOX_TOKEN: &str = "https://api.dropboxapi.com/oauth2/token";
const DROPBOX_API: &str = "https://api.dropboxapi.com/2";
const DROPBOX_CONTENT: &str = "https://content.dropboxapi.com/2";
/// Upload pieces: a multiple of 320 KiB, as OneDrive asks (Dropbox takes any size).
const CHUNK: u64 = 320 * 1024 * 32;

/// The providers that can be connected, as the settings list them.
pub const PROVIDERS: [(&str, &str); 2] = [("onedrive", "Microsoft OneDrive"), ("dropbox", "Dropbox")];

/// The account connected, as kept in cloud.json.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Account {
    provider: String,
    /// Who it is, to show in the settings.
    account: String,
    refresh_token: String,
}

/// How the cloud backups are doing, for the settings.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CloudStatus {
    /// The provider connected ("onedrive"), or empty.
    pub provider: String,
    pub provider_name: String,
    pub account: String,
    /// The providers that can be connected: (id, name), and whether this build has its registration.
    pub available: Vec<(String, String, bool)>,
    /// The newest backup uploaded, and when.
    pub last_upload: Option<String>,
    pub last_time: Option<DateTime<Utc>>,
    /// The backups of this database in the cloud, after the last upload.
    pub count: usize,
    pub error: Option<String>,
    pub busy: bool,
}

pub struct Cloud {
    path: PathBuf,
    account: Mutex<Account>,
    status: Mutex<CloudStatus>,
    /// One upload at a time.
    running: tokio::sync::Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn provider_name(id: &str) -> String {
    PROVIDERS.iter().find(|(p, _)| *p == id).map_or(String::new(), |(_, n)| n.to_string())
}

fn client_id(provider: &str) -> &'static str {
    match provider {
        "onedrive" => ONEDRIVE_CLIENT_ID,
        "dropbox" => DROPBOX_CLIENT_ID,
        _ => "",
    }
}

fn http() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(crate::commands::qrz_agent())
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())
}

fn random(n: usize) -> Result<String, String> {
    let mut bytes = vec![0u8; n];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

/// A provider's answer, or its own words for what went wrong.
async fn json(resp: reqwest::Response) -> Result<Value, String> {
    let code = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    if code.is_success() {
        return Ok(body);
    }
    let said = body["error_description"]
        .as_str()
        .or(body["error_summary"].as_str())
        .or(body["error"]["message"].as_str())
        .or(body["error"].as_str())
        .unwrap_or("")
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    Err(if said.is_empty() { format!("the server said {code}") } else { said })
}

/// A token endpoint for each provider: OneDrive's asks for the scope again, Dropbox's doesn't.
fn token_url(provider: &str) -> String {
    if provider == "dropbox" { DROPBOX_TOKEN.to_string() } else { format!("{MS_AUTH}/token") }
}

/// Dropbox's request arguments go in a header, which must be plain ASCII.
fn header_json(v: &Value) -> String {
    v.to_string().chars().map(|c| if c.is_ascii() { c.to_string() } else { format!("\\u{:04x}", c as u32) }).collect()
}

impl Cloud {
    pub fn new(config_dir: &Path) -> Cloud {
        let path = config_dir.join("cloud.json");
        let account: Account = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Cloud { path, account: Mutex::new(account), status: Mutex::new(CloudStatus::default()), running: tokio::sync::Mutex::new(()) }
    }

    fn save(&self, account: &Account) -> Result<(), String> {
        let text = serde_json::to_string_pretty(account).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        crate::settings::write_private(&tmp, text.as_bytes()).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    pub fn connected(&self) -> bool {
        !lock(&self.account).refresh_token.is_empty()
    }

    pub fn status(&self) -> CloudStatus {
        let account = lock(&self.account).clone();
        let mut s = lock(&self.status).clone();
        s.provider = if account.refresh_token.is_empty() { String::new() } else { account.provider.clone() };
        s.provider_name = provider_name(&s.provider);
        s.account = if s.provider.is_empty() { String::new() } else { account.account };
        s.available = PROVIDERS.iter().map(|(id, name)| (id.to_string(), name.to_string(), !client_id(id).is_empty())).collect();
        s
    }

    pub fn disconnect(&self) -> Result<(), String> {
        *lock(&self.account) = Account::default();
        *lock(&self.status) = CloudStatus::default();
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    /// Sign in to `provider` in the browser (`open` opens the page), and keep the account.
    pub async fn connect(&self, provider: &str, open: impl Fn(&str) -> Result<(), String>) -> Result<CloudStatus, String> {
        let client = client_id(provider);
        if client.is_empty() {
            return Err(format!("{} isn't available in this version yet", provider_name(provider)));
        }
        let verifier = random(48)?;
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let state = random(16)?;
        // The browser comes back to this computer: to whichever of its own addresses "localhost" is there.
        let dropbox = provider == "dropbox";
        let v4 = TcpListener::bind(("127.0.0.1", if dropbox { DROPBOX_PORT } else { 0 }))
            .await
            .map_err(|e| format!("Couldn't wait for the browser on this computer: {e}"))?;
        let port = v4.local_addr().map_err(|e| e.to_string())?.port();
        let v6 = TcpListener::bind(("::1", port)).await.ok();
        let redirect = format!("http://localhost:{port}");
        let mut url = reqwest::Url::parse(&if dropbox { DROPBOX_AUTH.to_string() } else { format!("{MS_AUTH}/authorize") }).map_err(|e| e.to_string())?;
        url.query_pairs_mut()
            .append_pair("client_id", client)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", &redirect)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &state);
        if dropbox {
            url.query_pairs_mut().append_pair("token_access_type", "offline");
        } else {
            url.query_pairs_mut().append_pair("response_mode", "query").append_pair("scope", MS_SCOPE).append_pair("prompt", "select_account");
        }
        open(url.as_str())?;

        let code = tokio::time::timeout(Duration::from_secs(300), async {
            loop {
                let (mut sock, _) = match &v6 {
                    Some(v6) => tokio::select! { a = v4.accept() => a, a = v6.accept() => a },
                    None => v4.accept().await,
                }
                .map_err(|e| e.to_string())?;
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let target = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let Ok(at) = reqwest::Url::parse(&format!("http://localhost{target}")) else { continue };
                let q = |k: &str| at.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
                let (code, error) = (q("code"), q("error_description").or(q("error")));
                if code.is_none() && error.is_none() {
                    // The browser asking for an icon, or something else: not the answer.
                    let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                    continue;
                }
                let ok = code.is_some() && q("state").as_deref() == Some(state.as_str());
                let page = if ok {
                    "<h2>QSOXchange is connected.</h2><p>You can close this tab and go back to QSOXchange.</p>"
                } else {
                    "<h2>QSOXchange wasn't connected.</h2><p>Close this tab and try again from QSOXchange.</p>"
                };
                let html = format!("<!doctype html><meta charset=utf-8><title>QSOXchange</title><body style=\"font-family:system-ui;margin:3em\">{page}</body>");
                let reply = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len());
                let _ = sock.write_all(reply.as_bytes()).await;
                return match (ok, code, error) {
                    (true, Some(code), _) => Ok(code),
                    (_, _, Some(e)) => Err(format!("Sign-in didn't finish: {e}")),
                    _ => Err("Sign-in didn't finish: the answer didn't match the request".to_string()),
                };
            }
        })
        .await
        .map_err(|_| "Sign-in took too long (5 minutes). Try again.".to_string())??;

        let http = http()?;
        let mut form = vec![
            ("client_id", client),
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("code_verifier", verifier.as_str()),
        ];
        if !dropbox {
            form.push(("scope", MS_SCOPE));
        }
        let tokens = json(http.post(token_url(provider)).form(&form).send().await.map_err(|e| e.to_string())?).await?;
        let access = tokens["access_token"].as_str().ok_or("No access was given")?;
        let refresh = tokens["refresh_token"].as_str().ok_or("No lasting sign-in was given")?.to_string();
        let who = if dropbox {
            let me = json(http.post(format!("{DROPBOX_API}/users/get_current_account")).bearer_auth(access).send().await.map_err(|e| e.to_string())?)
                .await
                .unwrap_or(Value::Null);
            [me["name"]["display_name"].as_str(), me["email"].as_str()].into_iter().flatten().map(str::to_string).collect::<Vec<_>>()
        } else {
            let me = json(http.get(format!("{GRAPH}/me?$select=displayName,userPrincipalName")).bearer_auth(access).send().await.map_err(|e| e.to_string())?)
                .await
                .unwrap_or(Value::Null);
            [me["displayName"].as_str(), me["userPrincipalName"].as_str()].into_iter().flatten().map(str::to_string).collect::<Vec<_>>()
        };
        let account = Account { provider: provider.to_string(), account: who.join(" · "), refresh_token: refresh };
        self.save(&account)?;
        *lock(&self.account) = account;
        *lock(&self.status) = CloudStatus::default();
        Ok(self.status())
    }

    /// A fresh access token, keeping the lasting sign-in the provider gives back with it.
    async fn access(&self, http: &reqwest::Client) -> Result<String, String> {
        let mut account = lock(&self.account).clone();
        let mut form = vec![
            ("client_id", client_id(&account.provider)),
            ("grant_type", "refresh_token"),
            ("refresh_token", account.refresh_token.as_str()),
        ];
        if account.provider != "dropbox" {
            form.push(("scope", MS_SCOPE));
        }
        let tokens = json(http.post(token_url(&account.provider)).form(&form).send().await.map_err(|e| e.to_string())?)
        .await
        .map_err(|e| format!("Couldn't sign in to {}: {e}. Connect it again in Settings › Backups.", provider_name(&account.provider)))?;
        if let Some(r) = tokens["refresh_token"].as_str().filter(|r| *r != account.refresh_token) {
            account.refresh_token = r.to_string();
            self.save(&account)?;
            *lock(&self.account) = account;
        }
        tokens["access_token"].as_str().map(str::to_string).ok_or_else(|| "No access was given".to_string())
    }

    /// The backups in QSOXchange's cloud folder: (name, id).
    async fn list(&self, http: &reqwest::Client, token: &str) -> Result<Vec<(String, String)>, String> {
        let mut found = Vec::new();
        if self.provider() == "dropbox" {
            // The app folder is the root: (name, path).
            let mut page = json(
                http.post(format!("{DROPBOX_API}/files/list_folder")).bearer_auth(token).json(&serde_json::json!({ "path": "" })).send().await.map_err(|e| e.to_string())?,
            )
            .await?;
            loop {
                for item in page["entries"].as_array().into_iter().flatten() {
                    if let (Some(name), Some(path)) = (item["name"].as_str(), item["path_lower"].as_str()) {
                        found.push((name.to_string(), path.to_string()));
                    }
                }
                if !page["has_more"].as_bool().unwrap_or(false) {
                    return Ok(found);
                }
                let cursor = page["cursor"].clone();
                page = json(
                    http.post(format!("{DROPBOX_API}/files/list_folder/continue"))
                        .bearer_auth(token)
                        .json(&serde_json::json!({ "cursor": cursor }))
                        .send()
                        .await
                        .map_err(|e| e.to_string())?,
                )
                .await?;
            }
        }
        let mut next = Some(format!("{GRAPH}/me/drive/special/approot/children?$select=id,name&$top=200"));
        while let Some(url) = next {
            let page = json(http.get(&url).bearer_auth(token).send().await.map_err(|e| e.to_string())?).await?;
            for item in page["value"].as_array().into_iter().flatten() {
                if let (Some(name), Some(id)) = (item["name"].as_str(), item["id"].as_str()) {
                    found.push((name.to_string(), id.to_string()));
                }
            }
            next = page["@odata.nextLink"].as_str().map(str::to_string);
        }
        Ok(found)
    }

    fn provider(&self) -> String {
        lock(&self.account).provider.clone()
    }

    /// Dropbox: an upload session, in pieces, then committed under its name.
    async fn upload_dropbox(&self, http: &reqwest::Client, token: &str, file: &Path, name: &str) -> Result<(), String> {
        let call = |what: &str, arg: Value, body: Vec<u8>| {
            http.post(format!("{DROPBOX_CONTENT}/files/{what}"))
                .bearer_auth(token)
                .header("Dropbox-API-Arg", header_json(&arg))
                .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
                .body(body)
                .send()
        };
        let start = json(call("upload_session/start", serde_json::json!({ "close": false }), Vec::new()).await.map_err(|e| e.to_string())?).await?;
        let session = start["session_id"].as_str().ok_or("Dropbox didn't start the upload")?.to_string();
        let mut f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let total = f.metadata().map_err(|e| e.to_string())?.len();
        let mut at = 0;
        while at < total {
            let len = CHUNK.min(total - at);
            let mut piece = vec![0u8; len as usize];
            f.seek(SeekFrom::Start(at)).and_then(|_| f.read_exact(&mut piece)).map_err(|e| format!("{}: {e}", file.display()))?;
            let arg = serde_json::json!({ "cursor": { "session_id": session, "offset": at }, "close": false });
            let resp = call("upload_session/append_v2", arg, piece).await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                json(resp).await?;
            }
            at += len;
        }
        let arg = serde_json::json!({
            "cursor": { "session_id": session, "offset": total },
            "commit": { "path": format!("/{name}"), "mode": "overwrite", "mute": true }
        });
        json(call("upload_session/finish", arg, Vec::new()).await.map_err(|e| e.to_string())?).await?;
        Ok(())
    }

    async fn upload(&self, http: &reqwest::Client, token: &str, file: &Path, name: &str) -> Result<(), String> {
        if self.provider() == "dropbox" {
            return self.upload_dropbox(http, token, file, name).await;
        }
        let session = json(
            http.post(format!("{GRAPH}/me/drive/special/approot:/{name}:/createUploadSession"))
                .bearer_auth(token)
                .json(&serde_json::json!({ "item": { "@microsoft.graph.conflictBehavior": "replace" } }))
                .send()
                .await
                .map_err(|e| e.to_string())?,
        )
        .await?;
        let url = session["uploadUrl"].as_str().ok_or("OneDrive didn't start the upload")?;
        let mut f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let total = f.metadata().map_err(|e| e.to_string())?.len();
        let mut at = 0;
        while at < total {
            let len = CHUNK.min(total - at);
            let mut piece = vec![0u8; len as usize];
            f.seek(SeekFrom::Start(at)).and_then(|_| f.read_exact(&mut piece)).map_err(|e| format!("{}: {e}", file.display()))?;
            // The upload address carries its own permission: no sign-in header with it.
            json(
                http.put(url)
                    .header("Content-Range", format!("bytes {at}-{}/{total}", at + len - 1))
                    .body(piece)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?,
            )
            .await?;
            at += len;
        }
        Ok(())
    }

    /// Upload the database's newest backup if the cloud hasn't got it, and remove the oldest there past the number
    /// kept. With `cfg.cloud_only`, the copies on this computer then go too, all but the newest.
    pub async fn sync(&self, cfg: &BackupConfig, db: &Path) {
        if !self.connected() {
            return;
        }
        let _one = self.running.lock().await;
        let Some(newest) = backup::list(cfg, db).pop() else { return };
        lock(&self.status).busy = true;
        let result = self.sync_inner(cfg, db, &newest).await;
        let mut s = lock(&self.status);
        s.busy = false;
        match result {
            Ok(count) => {
                s.error = None;
                s.count = count;
                s.last_upload = newest.file_name().map(|n| n.to_string_lossy().into_owned());
                s.last_time = Some(Utc::now());
            }
            Err(e) => s.error = Some(e),
        }
    }

    async fn sync_inner(&self, cfg: &BackupConfig, db: &Path, newest: &Path) -> Result<usize, String> {
        let http = http()?;
        let token = self.access(&http).await?;
        let name = newest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let stem = backup::stem(db);
        let mut ours: Vec<(String, String)> = self.list(&http, &token).await?.into_iter().filter(|(n, _)| backup::is_backup_of(n, &stem)).collect();
        if !ours.iter().any(|(n, _)| *n == name) {
            self.upload(&http, &token, newest, &name).await?;
            ours.push((name, String::new()));
        }
        ours.sort();
        let keep = cfg.keep.max(1) as usize;
        if ours.len() > keep {
            for (_, id) in ours.drain(..ours.len() - keep) {
                if id.is_empty() {
                    continue;
                }
                if self.provider() == "dropbox" {
                    let _ = http.post(format!("{DROPBOX_API}/files/delete_v2")).bearer_auth(&token).json(&serde_json::json!({ "path": id })).send().await;
                } else {
                    let _ = http.delete(format!("{GRAPH}/me/drive/items/{id}")).bearer_auth(&token).send().await;
                }
            }
        }
        if cfg.cloud_only {
            backup::prune_to(cfg, db, 1);
        }
        Ok(ours.len())
    }
}
