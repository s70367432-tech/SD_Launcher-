//! Microsoft / Xbox Live / Minecraft Services authentication.
//!
//! Implements the real, official flow used by the Java Edition launcher:
//! 1. Microsoft OAuth2 **device-code** grant (never asks for a password).
//! 2. Xbox Live "user.authenticate" → XBL token + UHS.
//! 3. XSTS "authorize" → XSTS token + UHS.
//! 4. Minecraft Services `login_with_xbox` → MC access token.
//! 5. Entitlements check → confirms Minecraft ownership.
//! 6. Profile fetch → username, UUID and skins.
//!
//! Tokens are later refreshed using the Microsoft `refresh_token`.

use crate::error::{Error, Result};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The public Minecraft/Java launcher client id used by the device-code flow.
pub const DEFAULT_CLIENT_ID: &str = "00000000402b5328";
/// Requested OAuth scopes.
pub const SCOPE: &str = "XboxLive.signin offline_access";

const MS_AUTHORITY: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const XBL_AUTH: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_AUTH: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_AUTH: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_ENTITLEMENTS: &str = "https://api.minecraftservices.com/entitlements/mcstore";
const MC_PROFILE: &str = "https://api.minecraftservices.com/minecraft/profile";
const MC_SKINS: &str = "https://api.minecraftservices.com/minecraft/profile/skins";

/// A reference to one of a player's skins.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SkinRef {
    pub id: String,
    pub url: String,
    /// `classic` or `slim`.
    pub variant: String,
    /// `minecraft` (official) or `local` (imported/exported).
    pub source: String,
}

/// A fully authenticated Microsoft/Minecraft account.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MicrosoftAccount {
    /// Local launcher id (uuid v4).
    pub id: String,
    /// Xbox user id (xuid).
    pub microsoft_id: String,
    /// Minecraft Java username.
    pub username: String,
    /// Minecraft player UUID (with dashes).
    pub uuid: String,
    /// Minecraft Services access token (short lived).
    pub access_token: String,
    pub access_token_expires: DateTime<Utc>,
    /// Microsoft refresh token (long lived).
    pub refresh_token: String,
    pub xsts_token: String,
    pub xbox_uhs: String,
    /// Avatar image URL.
    pub avatar_url: String,
    pub skins: Vec<SkinRef>,
    pub selected_skin: Option<SkinRef>,
}

impl MicrosoftAccount {
    /// True when the MC access token is (almost) expired and should be refreshed.
    pub fn is_expired(&self) -> bool {
        Utc::now() + Duration::minutes(5) >= self.access_token_expires
    }

    /// `Bearer` authorization header value.
    pub fn bearer(&self) -> String {
        format!("Bearer {}", self.access_token)
    }
}

/// Everything the UI needs to show during the device-code login.
#[derive(Clone, Debug)]
pub enum AuthEvent {
    /// Show this URL and code to the user, then wait.
    ShowCode { verification_uri: String, user_code: String },
    /// Still waiting for the user to finish signing in.
    Waiting,
    /// Exchanging tokens with Microsoft / Xbox / Minecraft.
    Exchanging,
    /// Verifying game ownership and fetching the profile.
    Verifying,
    /// Finished successfully.
    Done,
    /// Reached an unrecoverable error.
    Error(String),
}

/// Output of the device-code request.
#[derive(Clone, Debug)]
pub struct DeviceCode {
    pub user_code: String,
    pub device_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: String,
}

#[derive(Deserialize)]
struct DeviceCodeResponse {
    user_code: String,
    device_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: u64,
    message: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    token_type: String,
    expires_in: u64,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    id_token: Option<String>,
}

#[derive(Serialize)]
struct XblRequest {
    properties: XblProperties,
    relying_party: String,
    token_type: String,
}
#[derive(Serialize)]
struct XblProperties {
    auth_method: String,
    site_name: String,
    rps_ticket: String,
}
#[derive(Deserialize)]
struct XblResponse {
    token: String,
    display_claims: XblClaims,
}
#[derive(Deserialize)]
struct XblClaims {
    xui: Vec<XblXui>,
}
#[derive(Deserialize)]
struct XblXui {
    uhs: String,
}

#[derive(Serialize)]
struct XstsRequest {
    properties: XstsProperties,
    relying_party: String,
    token_type: String,
}
#[derive(Serialize)]
struct XstsProperties {
    sandbox_id: String,
    user_tokens: Vec<String>,
}
#[derive(Deserialize)]
struct XstsResponse {
    token: String,
    display_claims: XblClaims,
}

#[derive(Serialize)]
struct McLoginRequest {
    identity_token: String,
}
#[derive(Deserialize)]
struct McLoginResponse {
    access_token: String,
    expires_in: u64,
    username: String,
}

#[derive(Deserialize)]
struct Entitlements {
    items: Vec<HashMap<String, String>>,
}

#[derive(Deserialize)]
struct McProfile {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<McSkin>,
}
#[derive(Deserialize)]
struct McSkin {
    id: String,
    #[serde(default)]
    state: Option<String>,
    url: String,
    #[serde(default)]
    variant: String,
}

enum PollOutcome {
    Token(TokenResponse),
    Pending,
    Fatal(String),
}

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

/// Step 1: request a device code from Microsoft.
pub async fn request_device_code(
    client_id: &str,
    scope: &str,
) -> Result<DeviceCode> {
    let body = [
        ("client_id", client_id),
        ("scope", scope),
    ];
    let resp = client()
        .post(format!("{MS_AUTHORITY}/devicecode"))
        .form(&body)
        .send()
        .await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(Error::Auth(format!("device code request failed: {text}")));
    }
    let d: DeviceCodeResponse = serde_json::from_str(&text)?;
    Ok(DeviceCode {
        user_code: d.user_code,
        device_code: d.device_code,
        verification_uri: d.verification_uri,
        expires_in: d.expires_in,
        interval: d.interval.max(1),
        message: d.message,
    })
}

async fn exchange_once(device_code: &str, client_id: &str) -> Result<PollOutcome> {
    let body = [
        ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ("client_id", client_id),
        ("device_code", device_code),
    ];
    let resp = client()
        .post(format!("{MS_AUTHORITY}/token"))
        .form(&body)
        .send()
        .await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if status.is_success() {
        let t: TokenResponse = serde_json::from_str(&text)?;
        return Ok(PollOutcome::Token(t));
    }
    // Microsoft returns OAuth errors as 400 with an `error` field.
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(err) = val.get("error").and_then(|e| e.as_str()) {
            match err {
                "authorization_pending" => return Ok(PollOutcome::Pending),
                "slow_down" => return Ok(PollOutcome::Pending),
                "authorization_declined" => {
                    return Ok(PollOutcome::Fatal("You declined the sign-in".into()))
                }
                "expired_token" => {
                    return Ok(PollOutcome::Fatal("The code expired, please retry".into()))
                }
                other => return Ok(PollOutcome::Fatal(format!("auth error: {other}"))),
            }
        }
    }
    Ok(PollOutcome::Fatal(format!("token exchange failed: {text}")))
}

/// Step 2: poll until the user completes sign-in (or we time out / fail).
pub async fn poll_for_token(
    device_code: &DeviceCode,
    client_id: &str,
    listener: Option<&dyn Fn(AuthEvent)>,
    max_wait_secs: u64,
) -> Result<TokenResponse> {
    let deadline = Utc::now() + Duration::seconds(max_wait_secs as i64);
    loop {
        match exchange_once(&device_code.device_code, client_id).await? {
            PollOutcome::Token(t) => return Ok(t),
            PollOutcome::Pending => {
                if let Some(l) = listener {
                    l(AuthEvent::Waiting);
                }
            }
            PollOutcome::Fatal(msg) => return Err(Error::Auth(msg)),
        }
        if Utc::now() >= deadline {
            return Err(Error::Auth("timed out waiting for sign-in".into()));
        }
        tokio::time::sleep(std::time::Duration::from_secs(device_code.interval)).await;
    }
}

async fn xbox_authenticate(ms_token: &str) -> Result<(String, String)> {
    let req = XblRequest {
        properties: XblProperties {
            auth_method: "RPS".into(),
            site_name: "user.auth.xboxlive.com".into(),
            rps_ticket: format!("d={ms_token}"),
        },
        relying_party: "http://auth.xboxlive.com".into(),
        token_type: "JWT".into(),
    };
    let resp = client().post(XBL_AUTH).json(&req).send().await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(Error::Auth(format!("Xbox Live auth failed: {text}")));
    }
    let r: XblResponse = serde_json::from_str(&text)?;
    let uhs = r
        .display_claims
        .xui
        .first()
        .map(|x| x.uhs.clone())
        .ok_or_else(|| Error::Auth("Xbox Live response missing UHS".into()))?;
    Ok((r.token, uhs))
}

async fn xsts_authorize(xbl_token: &str) -> Result<(String, String)> {
    let req = XstsRequest {
        properties: XstsProperties {
            sandbox_id: "RETAIL".into(),
            user_tokens: vec![xbl_token.to_string()],
        },
        relying_party: "rp://api.minecraftservices.com/".into(),
        token_type: "JWT".into(),
    };
    let resp = client().post(XSTS_AUTH).json(&req).send().await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        // 401 with XErr 2148916233/6238 means the account has no Xbox profile / is under age.
        if text.contains("2148916238") {
            return Err(Error::Auth(
                "This Microsoft account is a child account without an Xbox profile".into(),
            ));
        }
        return Err(Error::Auth(format!("XSTS authorize failed: {text}")));
    }
    let r: XstsResponse = serde_json::from_str(&text)?;
    let uhs = r
        .display_claims
        .xui
        .first()
        .map(|x| x.uhs.clone())
        .ok_or_else(|| Error::Auth("XSTS response missing UHS".into()))?;
    Ok((r.token, uhs))
}

async fn minecraft_login(xsts_token: &str, uhs: &str) -> Result<String> {
    let req = McLoginRequest {
        identity_token: format!("XBL3.0 x={uhs};{xsts_token}"),
    };
    let resp = client().post(MC_AUTH).json(&req).send().await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(Error::Auth(format!("Minecraft login failed: {text}")));
    }
    let r: McLoginResponse = serde_json::from_str(&text)?;
    Ok(r.access_token)
}

async fn check_entitlements(mc_token: &str) -> Result<()> {
    let resp = client()
        .get(MC_ENTITLEMENTS)
        .header("Authorization", format!("Bearer {mc_token}"))
        .send()
        .await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(Error::Auth(format!("entitlements check failed: {text}")));
    }
    let e: Entitlements = serde_json::from_str(&text)?;
    let owns = e.items.iter().any(|m| {
        m.get("name").map(|n| n == "product_minecraft" || n == "game_minecraft").unwrap_or(false)
            || m.get("item").map(|n| n == "product_minecraft" || n == "game_minecraft").unwrap_or(false)
    });
    if !owns {
        return Err(Error::NoMinecraftOwnership);
    }
    Ok(())
}

async fn fetch_profile(mc_token: &str) -> Result<(String, String, Vec<SkinRef>)> {
    let resp = client()
        .get(MC_PROFILE)
        .header("Authorization", format!("Bearer {mc_token}"))
        .send()
        .await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(Error::Auth(format!("profile fetch failed: {text}")));
    }
    let p: McProfile = serde_json::from_str(&text)?;
    let skins = p
        .skins
        .into_iter()
        .filter(|s| s.state.as_deref() == Some("ACTIVE") || s.state.is_none())
        .map(|s| SkinRef {
            id: s.id,
            url: s.url,
            variant: if s.variant == "SLIM" { "slim".into() } else { "classic".into() },
            source: "minecraft".into(),
        })
        .collect();
    let uuid = format_uuid(&p.id);
    Ok((p.name, uuid, skins))
}

/// Run the full interactive sign-in flow.
pub async fn authenticate(
    client_id: &str,
    scope: &str,
    listener: Option<&dyn Fn(AuthEvent)>,
    max_wait_secs: u64,
) -> Result<MicrosoftAccount> {
    if let Some(l) = listener {
        l(AuthEvent::Exchanging);
    }
    let dc = request_device_code(client_id, scope).await?;
    if let Some(l) = listener {
        l(AuthEvent::ShowCode {
            verification_uri: dc.verification_uri.clone(),
            user_code: dc.user_code.clone(),
        });
    }
    let token = poll_for_token(&dc, client_id, listener, max_wait_secs).await?;
    if let Some(l) = listener {
        l(AuthEvent::Exchanging);
    }
    let (xbl, uhs1) = xbox_authenticate(&token.access_token).await?;
    let (xsts, uhs2) = xsts_authorize(&xbl).await?;
    let mc = minecraft_login(&xsts, &uhs2).await?;
    if let Some(l) = listener {
        l(AuthEvent::Verifying);
    }
    check_entitlements(&mc).await?;
    let (username, uuid, skins) = fetch_profile(&mc).await?;
    let selected = skins.first().cloned();
    if let Some(l) = listener {
        l(AuthEvent::Done);
    }
    Ok(MicrosoftAccount {
        id: uuid::Uuid::new_v4().to_string(),
        microsoft_id: uhs1,
        username,
        uuid: uuid.clone(),
        access_token: mc,
        access_token_expires: Utc::now() + Duration::seconds(token.expires_in as i64),
        refresh_token: token.refresh_token.unwrap_or_default(),
        xsts_token: xsts,
        xbox_uhs: uhs2,
        avatar_url: format!("https://mc-heads.net/avatar/{uuid}/64"),
        skins,
        selected_skin: selected,
    })
}

/// Refresh an account's Minecraft access token using its Microsoft refresh token.
pub async fn refresh(account: &MicrosoftAccount, client_id: &str) -> Result<MicrosoftAccount> {
    if account.refresh_token.is_empty() {
        return Err(Error::Auth(
            "no refresh token available; please sign in again".into(),
        ));
    }
    let body = [
        ("grant_type", "refresh_token"),
        ("client_id", client_id),
        ("refresh_token", &account.refresh_token),
        ("scope", SCOPE),
    ];
    let resp = client()
        .post(format!("{MS_AUTHORITY}/token"))
        .form(&body)
        .send()
        .await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(Error::Auth(format!("token refresh failed: {text}")));
    }
    let t: TokenResponse = serde_json::from_str(&text)?;
    let (xbl, _) = xbox_authenticate(&t.access_token).await?;
    let (xsts, uhs) = xsts_authorize(&xbl).await?;
    let mc = minecraft_login(&xsts, &uhs).await?;
    let mut updated = account.clone();
    updated.access_token = mc;
    updated.access_token_expires = Utc::now() + Duration::seconds(t.expires_in as i64);
    updated.xsts_token = xsts;
    updated.xbox_uhs = uhs;
    if let Some(rt) = t.refresh_token {
        updated.refresh_token = rt;
    }
    Ok(updated)
}

/// Upload a skin (PNG) to the authenticated account.
pub async fn change_skin(account: &MicrosoftAccount, png: Vec<u8>, variant: &str) -> Result<()> {
    let part = reqwest::multipart::Part::bytes(png)
        .file_name("skin.png")
        .mime_str("image/png")?;
    let form = reqwest::multipart::Form::new().part("file", part);
    let resp = client()
        .post(MC_SKINS)
        .query(&[("variant", variant)])
        .header("Authorization", account.bearer())
        .multipart(form)
        .send()
        .await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(Error::Auth(format!("skin upload failed: {text}")));
    }
    Ok(())
}

/// Insert dashes into a 32-char UUID string if missing.
pub fn format_uuid(raw: &str) -> String {
    let s = raw.trim();
    if s.len() == 32 && !s.contains('-') {
        format!(
            "{}-{}-{}-{}-{}",
            &s[0..8], &s[8..12], &s[12..16], &s[16..20], &s[20..32]
        )
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_device_code() {
        let json = r#"{"user_code":"ABCD","device_code":"dc","verification_uri":"https://microsoft.com/link","expires_in":900,"interval":5,"message":"msg"}"#;
        let d: DeviceCodeResponse = serde_json::from_str(json).unwrap();
        assert_eq!(d.user_code, "ABCD");
        assert_eq!(d.interval, 5);
    }

    #[test]
    fn parse_xbl() {
        let json = r#"{"Token":"xbl-tok","DisplayClaims":{"xui":[{"uhs":"uhs-1"}]}}"#;
        let r: XblResponse = serde_json::from_str(json).unwrap();
        assert_eq!(r.token, "xbl-tok");
        assert_eq!(r.display_claims.xui[0].uhs, "uhs-1");
    }

    #[test]
    fn parse_mc_login() {
        let json = r#"{"access_token":"mc-tok","expires_in":86400,"username":"uuid-123"}"#;
        let r: McLoginResponse = serde_json::from_str(json).unwrap();
        assert_eq!(r.access_token, "mc-tok");
        assert_eq!(r.expires_in, 86400);
    }

    #[test]
    fn parse_profile() {
        let json = r#"{"id":"b6ecb7a0d3a34b59b9e3b6c5c9a8b7c6","name":"Notch","skins":[{"id":"s1","state":"ACTIVE","url":"https://textures/s1","variant":"SLIM"}]}"#;
        let p: McProfile = serde_json::from_str(json).unwrap();
        assert_eq!(p.name, "Notch");
        assert_eq!(p.skins[0].variant, "SLIM");
    }

    #[test]
    fn format_uuid_inserts_dashes() {
        assert_eq!(
            format_uuid("b6ecb7a0d3a34b59b9e3b6c5c9a8b7c6"),
            "b6ecb7a0-d3a3-4b59-b9e3-b6c5c9a8b7c6"
        );
        assert_eq!(
            format_uuid("b6ecb7a0-d3a3-4b59-b9e3-b6c5c9a8b7c6"),
            "b6ecb7a0-d3a3-4b59-b9e3-b6c5c9a8b7c6"
        );
    }
}
