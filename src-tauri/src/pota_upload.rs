//! Uploading an activation's log to POTA: signed in to pota.app (its Amazon Cognito user pool, the way its own web
//! page signs in), each park and UTC day's file sent to its ADIF upload, and the upload jobs read back.
//!
//! POTA has no public API for this yet, so it's switched off until POTA has said QSOXchange may: until then nothing is
//! sent to POTA, and the files go to pota.app by hand (Park upload files). The one switch, with POTA_UPLOAD_ALLOWED in
//! src/lib/pota.ts.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Off until POTA has approved QSOXchange uploading for its activators.
pub const POTA_UPLOAD_ALLOWED: bool = false;

const COGNITO: &str = "https://cognito-idp.us-east-2.amazonaws.com/";
const POOL_ID: &str = "us-east-2_nA5jZ0klh";
const CLIENT_ID: &str = "7hluqct0n2nckib7i7sd5753oa";
const API: &str = "https://api.pota.app";

/// Your pota.app login: the email (or callsign) and password you sign in to pota.app with.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PotaConfig {
    pub username: String,
    pub password: String,
}

fn switched_off() -> Result<(), String> {
    if POTA_UPLOAD_ALLOWED {
        Ok(())
    } else {
        Err("Uploading to POTA is waiting on POTA's approval: upload the park files at pota.app for now".into())
    }
}

/// One call to Cognito: `target` (InitiateAuth, RespondToAuthChallenge) with `body`.
async fn cognito(target: &str, body: Value) -> Result<Value, String> {
    let r = crate::commands::shared_http()
        .post(COGNITO)
        .header("X-Amz-Target", format!("AWSCognitoIdentityProviderService.{target}"))
        .header("Content-Type", "application/x-amz-json-1.1")
        .body(body.to_string())
        .send()
        .await
        .map_err(|e| crate::http::describe("pota.app's sign-in", e))?;
    let ok = r.status().is_success();
    let text = r.text().await.map_err(|e| crate::http::describe("pota.app's sign-in", e))?;
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if ok {
        Ok(v)
    } else {
        Err(cognito_error(&v))
    }
}

/// Cognito's error, as a sentence: a wrong password says so.
fn cognito_error(v: &Value) -> String {
    let kind = v["__type"].as_str().unwrap_or_default();
    let kind = kind.rsplit('#').next().unwrap_or(kind);
    let message = v["message"].as_str().unwrap_or_default();
    match kind {
        "NotAuthorizedException" | "UserNotFoundException" => "pota.app turned down the sign-in: check the username and password".into(),
        "UserNotConfirmedException" => "Your pota.app account isn't confirmed yet: finish signing up at pota.app".into(),
        "" if message.is_empty() => "pota.app's sign-in didn't answer as expected".into(),
        _ if message.is_empty() => format!("pota.app's sign-in said {kind}"),
        _ => format!("pota.app's sign-in said: {message}"),
    }
}

/// Signed in: the ID token pota.app's API takes.
pub async fn sign_in(c: &PotaConfig) -> Result<String, String> {
    let username = c.username.trim();
    if username.is_empty() || c.password.is_empty() {
        return Err("Set your pota.app username and password in Settings › Integrations › POTA".into());
    }
    let srp = cognito_srp::SrpClient::new(username, &c.password, POOL_ID, CLIENT_ID, None);
    let params = srp.get_auth_params().map_err(|e| format!("Couldn't start the sign-in: {e}"))?;
    let started = cognito("InitiateAuth", json!({ "AuthFlow": "USER_SRP_AUTH", "ClientId": CLIENT_ID, "AuthParameters": params })).await?;
    if started["ChallengeName"].as_str() != Some("PASSWORD_VERIFIER") {
        return Err(format!("pota.app's sign-in asked for {}, which QSOXchange can't answer", started["ChallengeName"].as_str().unwrap_or("something else")));
    }
    let challenge: HashMap<String, String> = serde_json::from_value(started["ChallengeParameters"].clone()).map_err(|_| "pota.app's sign-in didn't answer as expected".to_string())?;
    let answer = srp.process_challenge(challenge).map_err(|e| format!("Couldn't answer pota.app's sign-in: {e}"))?;
    let done = cognito(
        "RespondToAuthChallenge",
        json!({ "ChallengeName": "PASSWORD_VERIFIER", "ClientId": CLIENT_ID, "ChallengeResponses": answer }),
    )
    .await?;
    id_token(&done)
}

fn id_token(v: &Value) -> Result<String, String> {
    if let Some(next) = v["ChallengeName"].as_str() {
        // Two-step sign-in (a code by text or an app), or a new password to set: done at pota.app, not here.
        return Err(format!("pota.app's sign-in asked for {next}: sign in at pota.app once, then try again"));
    }
    v["AuthenticationResult"]["IdToken"]
        .as_str()
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "pota.app's sign-in didn't give a token".into())
}

/// Sign in, to check the login: the callsigns on the account.
pub async fn test(c: &PotaConfig) -> Result<String, String> {
    switched_off()?;
    let token = sign_in(c).await?;
    let r = crate::commands::shared_http()
        .get(format!("{API}/user/callsigns"))
        .header("Authorization", &token)
        .send()
        .await
        .map_err(|e| crate::http::describe("pota.app", e))?;
    let calls: Value = r.json().await.unwrap_or(Value::Null);
    let calls = callsigns(&calls);
    Ok(if calls.is_empty() { "Signed in to pota.app".into() } else { format!("Signed in to pota.app as {}", calls.join(", ")) })
}

fn callsigns(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| c.as_str().or_else(|| c["callsign"].as_str()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Send each file (its name and text) to pota.app's upload: one sentence for each.
pub async fn upload(c: &PotaConfig, files: Vec<(String, String)>) -> Result<Vec<String>, String> {
    switched_off()?;
    if files.is_empty() {
        return Err("No POTA contacts to upload: is your park set in the log setup?".into());
    }
    let token = sign_in(c).await?;
    let mut out = Vec::new();
    for (name, text) in files {
        let part = reqwest::multipart::Part::text(text)
            .file_name(name.clone())
            .mime_str("application/octet-stream")
            .map_err(|e| e.to_string())?;
        let form = reqwest::multipart::Form::new().part("adif", part);
        let sent = crate::commands::shared_http()
            .post(format!("{API}/adif"))
            .header("Authorization", &token)
            .multipart(form)
            .send()
            .await;
        out.push(match sent {
            Err(e) => format!("✗ {name}: {}", crate::http::describe("pota.app", e)),
            Ok(r) if r.status().is_success() => format!("✓ {name}: sent, POTA is processing it"),
            Ok(r) => {
                let status = r.status();
                let body = r.text().await.unwrap_or_default();
                format!("✗ {name}: {}", upload_error(status.as_u16(), &body))
            }
        });
    }
    Ok(out)
}

fn upload_error(status: u16, body: &str) -> String {
    let said = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["message"].as_str().or_else(|| v["error"].as_str()).map(str::to_string))
        .unwrap_or_else(|| body.trim().chars().take(200).collect());
    match (status, said.is_empty()) {
        (401 | 403, _) => "pota.app didn't take the sign-in".into(),
        (_, true) => format!("pota.app answered {status}"),
        _ => format!("pota.app said: {said}"),
    }
}

/// An upload POTA has (or is still working on): what became of it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PotaJob {
    pub reference: String,
    pub park: String,
    pub submitted: String,
    /// "Waiting", "Processing", "Done", "Duplicate" or "Failed".
    pub status: String,
    pub total: i64,
    pub inserted: i64,
    pub callsign: String,
}

/// The account's upload jobs, newest first.
pub async fn jobs(c: &PotaConfig) -> Result<Vec<PotaJob>, String> {
    switched_off()?;
    let token = sign_in(c).await?;
    let r = crate::commands::shared_http()
        .get(format!("{API}/user/jobs"))
        .header("Authorization", &token)
        .send()
        .await
        .map_err(|e| crate::http::describe("pota.app", e))?;
    if !r.status().is_success() {
        return Err(format!("pota.app answered {} for the uploads", r.status().as_u16()));
    }
    let v: Value = r.json().await.map_err(|e| crate::http::describe("pota.app", e))?;
    Ok(parse_jobs(&v))
}

fn parse_jobs(v: &Value) -> Vec<PotaJob> {
    let mut jobs: Vec<PotaJob> = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|j| PotaJob {
            reference: j["reference"].as_str().unwrap_or_default().to_string(),
            park: j["parkName"].as_str().unwrap_or_default().to_string(),
            submitted: j["submitted"].as_str().unwrap_or_default().to_string(),
            status: match j["status"].as_i64() {
                Some(0) => "Waiting",
                Some(1) => "Processing",
                Some(2) => "Done",
                Some(3) => "Duplicate",
                _ => "Failed",
            }
            .to_string(),
            total: j["total"].as_i64().unwrap_or(0),
            inserted: j["inserted"].as_i64().unwrap_or(0),
            callsign: j["callsignUsed"].as_str().unwrap_or_default().to_string(),
        })
        .collect();
    jobs.sort_by(|a, b| b.submitted.cmp(&a.submitted));
    jobs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switched_off_sends_nothing() {
        assert!(!POTA_UPLOAD_ALLOWED);
        let c = PotaConfig { username: "me@example.com".into(), password: "x".into() };
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        assert!(rt.block_on(upload(&c, vec![("a.adi".into(), "x".into())])).unwrap_err().contains("approval"));
        assert!(rt.block_on(test(&c)).unwrap_err().contains("approval"));
        assert!(rt.block_on(jobs(&c)).unwrap_err().contains("approval"));
    }

    #[test]
    fn reads_the_token_or_the_step_it_cant_do() {
        let ok = json!({ "AuthenticationResult": { "IdToken": "abc", "ExpiresIn": 3600 } });
        assert_eq!(id_token(&ok).unwrap(), "abc");
        let mfa = json!({ "ChallengeName": "SMS_MFA" });
        assert!(id_token(&mfa).unwrap_err().contains("SMS_MFA"));
        assert!(id_token(&json!({})).is_err());
    }

    #[test]
    fn says_a_wrong_password_plainly() {
        let v = json!({ "__type": "NotAuthorizedException", "message": "Incorrect username or password." });
        assert!(cognito_error(&v).contains("check the username and password"));
        let v = json!({ "__type": "com.amazonaws#TooManyRequestsException", "message": "Slow down" });
        assert_eq!(cognito_error(&v), "pota.app's sign-in said: Slow down");
    }

    #[test]
    fn reads_jobs_newest_first() {
        let v = json!([
            { "jobId": 1, "status": 2, "submitted": "2026-12-01T10:00:00", "reference": "VK-0001", "parkName": "A", "total": 12, "inserted": 12, "callsignUsed": "VK5IR" },
            { "jobId": 2, "status": -1, "submitted": "2026-12-02T10:00:00", "reference": "VK-0002", "parkName": "B", "total": 3, "inserted": 0, "callsignUsed": "VK5IR" }
        ]);
        let jobs = parse_jobs(&v);
        assert_eq!(jobs[0].reference, "VK-0002");
        assert_eq!(jobs[0].status, "Failed");
        assert_eq!(jobs[1].status, "Done");
        assert_eq!(jobs[1].inserted, 12);
    }

    #[test]
    fn reads_callsigns_either_way() {
        assert_eq!(callsigns(&json!(["VK5IR", { "callsign": "VK5IR/P" }])), vec!["VK5IR", "VK5IR/P"]);
    }
}
