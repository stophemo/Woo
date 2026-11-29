//! 一次性配对串/二维码：把 vaultKey 从一台设备传到另一台设备。
//!
//! 配对串包含 WebDAV 账号和 vaultKey，等同临时钥匙；有效期 60 秒。

use chrono::Utc;
use qrcode::render::svg;
use qrcode::QrCode;
use serde::{Deserialize, Serialize};

use super::recovery::RecoveryRestored;
use crate::services::webdav_space::account;
use crate::services::webdav_space::identity;
use woo_sync_core::crypto::{base64url_decode, base64url_encode};

const PREFIX: &str = "WOO-PAIR:2:";
const TTL_SECONDS: i64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairingPayload {
    endpoint: String,
    username: String,
    password: String,
    vault_id: String,
    vault_key: String,
    expires: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingCreated {
    pub payload: String,
    pub svg: String,
    pub expires_at: i64,
}

pub fn create() -> Result<PairingCreated, String> {
    let account =
        account::configured_account()?.ok_or_else(|| "请先配置 WebDAV 账号".to_string())?;
    let identity =
        identity::configured_identity()?.ok_or_else(|| "请先加入或创建同步空间".to_string())?;
    let expires = Utc::now().timestamp() + TTL_SECONDS;
    let payload = PairingPayload {
        endpoint: account.endpoint,
        username: account.username,
        password: account.app_password,
        vault_id: identity.vault_id,
        vault_key: identity.vault_key,
        expires,
    };
    let bytes =
        serde_json::to_vec(&payload).map_err(|error| format!("序列化配对信息失败：{error}"))?;
    let code = format!("{PREFIX}{}", base64url_encode(&bytes));
    let qr = QrCode::new(code.as_bytes()).map_err(|error| format!("生成二维码失败：{error}"))?;
    let svg = qr.render::<svg::Color>().min_dimensions(240, 240).build();
    Ok(PairingCreated {
        payload: code,
        svg,
        expires_at: expires,
    })
}

pub fn import(payload: &str) -> Result<RecoveryRestored, String> {
    let raw = payload
        .trim()
        .strip_prefix(PREFIX)
        .ok_or_else(|| "配对串格式不正确".to_string())?;
    let bytes = base64url_decode(raw).map_err(|_| "配对串编码无效".to_string())?;
    let payload: PairingPayload =
        serde_json::from_slice(&bytes).map_err(|_| "配对串内容损坏".to_string())?;
    if payload.expires < Utc::now().timestamp() {
        return Err("配对串已过期，请在旧设备重新生成".to_string());
    }
    account::save_account(&payload.endpoint, &payload.username, Some(payload.password))?;
    let key_bytes =
        base64url_decode(&payload.vault_key).map_err(|_| "配对串中的密钥编码无效".to_string())?;
    let vault_key = <[u8; 32]>::try_from(key_bytes.as_slice())
        .map_err(|_| "配对串中的密钥长度无效".to_string())?;
    let identity = identity::join_identity(&payload.vault_id, &vault_key)?;
    identity::save_identity(&identity)?;
    Ok(RecoveryRestored {
        vault_id: identity.vault_id,
        device_id: identity.device_id,
    })
}
