//! 本地恢复码：用 Argon2id 派生密钥包裹 vaultKey。
//!
//! 恢复码只由用户保存；云端只保存被恢复码包裹的 vaultKey（密文）。

use std::path::PathBuf;
use std::time::Duration;

use argon2::Argon2;
use serde::{Deserialize, Serialize};
use woo_sync_core::crypto::{
    aes256_gcm_open, aes256_gcm_seal, base64url_decode, base64url_encode, random_bytes,
};
use woo_sync_core::wire::EncryptedEnvelope;

use crate::db;
use crate::services::webdav_space::account;
use crate::services::webdav_space::client::{ensure_collection, RemoteStore, WebdavClient};
use crate::services::webdav_space::identity;

const RECOVERY_FILE: &str = "markdown-recovery.json";
const VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecoveryFile {
    version: u32,
    vault_id: String,
    salt: String,
    wrapped: EncryptedEnvelope,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryGenerated {
    pub code: String,
    pub local_path: String,
    pub uploaded: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryRestored {
    pub vault_id: String,
    pub device_id: String,
}

fn local_path() -> PathBuf {
    db::data_dir().join(RECOVERY_FILE)
}

fn aad(vault_id: &str) -> String {
    format!("woo-mv-recovery-v1|{vault_id}")
}

fn derive_key(code: &str, salt: &[u8]) -> Result<[u8; 32], String> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(code.as_bytes(), salt, &mut key)
        .map_err(|error| format!("派生恢复密钥失败：{error}"))?;
    Ok(key)
}

fn write_local(file: &RecoveryFile) -> Result<PathBuf, String> {
    let path = local_path();
    let bytes =
        serde_json::to_vec_pretty(file).map_err(|error| format!("序列化恢复文件失败：{error}"))?;
    std::fs::write(&path, bytes).map_err(|error| format!("写入恢复文件失败：{error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(path)
}

fn client_for(account: &account::WebDavAccount) -> Result<WebdavClient, String> {
    WebdavClient::new(
        &account.endpoint,
        &account.username,
        &account.app_password,
        false,
        Duration::from_millis(300),
    )
}

pub async fn generate() -> Result<RecoveryGenerated, String> {
    let account =
        account::configured_account()?.ok_or_else(|| "请先配置 WebDAV 账号".to_string())?;
    let identity =
        identity::configured_identity()?.ok_or_else(|| "请先加入或创建同步空间".to_string())?;
    let vault_key = identity::decode_vault_key(&identity)?;

    let code = base64url_encode(&random_bytes::<32>()?);
    let salt = random_bytes::<16>()?;
    let key = derive_key(&code, &salt)?;
    let wrapped = aes256_gcm_seal(&vault_key, &key, None, aad(&identity.vault_id).as_bytes())?;
    let file = RecoveryFile {
        version: VERSION,
        vault_id: identity.vault_id.clone(),
        salt: base64url_encode(&salt),
        wrapped,
    };
    let path = write_local(&file)?;

    let client = client_for(&account)?;
    ensure_collection(&client, &format!("v2/{}", identity.vault_id))
        .await
        .map_err(|error| error.to_string())?;
    let bytes =
        serde_json::to_vec(&file).map_err(|error| format!("序列化恢复文件失败：{error}"))?;
    let uploaded = client
        .put(
            &format!("v2/{}/recovery.json", identity.vault_id),
            &bytes,
            false,
        )
        .await
        .is_ok();

    Ok(RecoveryGenerated {
        code,
        local_path: path.to_string_lossy().to_string(),
        uploaded,
    })
}

pub async fn restore(code: &str) -> Result<RecoveryRestored, String> {
    let code = code.trim();
    if code.is_empty() {
        return Err("请输入恢复码".to_string());
    }
    let account =
        account::configured_account()?.ok_or_else(|| "请先配置 WebDAV 账号".to_string())?;
    let client = client_for(&account)?;
    let roots = client.list("v2").await.map_err(|error| error.to_string())?;

    for root in roots {
        if !root.is_dir || root.name.starts_with('.') {
            continue;
        }
        let Some(bytes) = client
            .get(&format!("v2/{}/recovery.json", root.name))
            .await
            .map_err(|error| error.to_string())?
        else {
            continue;
        };
        let file: RecoveryFile = match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(_) => continue,
        };
        if file.version != VERSION {
            continue;
        }
        let salt = match base64url_decode(&file.salt) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let key = derive_key(code, &salt)?;
        let plaintext = match aes256_gcm_open(&file.wrapped, &key, aad(&file.vault_id).as_bytes()) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let vault_key = <[u8; 32]>::try_from(plaintext.as_slice())
            .map_err(|_| "恢复文件中的密钥长度无效".to_string())?;
        let restored = identity::join_identity(&file.vault_id, &vault_key)?;
        identity::save_identity(&restored)?;
        return Ok(RecoveryRestored {
            vault_id: restored.vault_id,
            device_id: restored.device_id,
        });
    }

    Err("恢复码不匹配任何云端空间，或该空间没有恢复文件".to_string())
}
