//! Markdown 文件库的 WebDAV 增量同步（v2 布局）。
//!
//! 复用现有 WebDAV 账号、设备和 vaultKey；不复用旧的 HTML 文档同步格式。

use std::path::Path;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use woo_sync_core::crypto::{aes256_gcm_open, aes256_gcm_seal};
use woo_sync_core::wire::EncryptedEnvelope;

use super::{apply_remote_blocks, apply_remote_delete, read_block_hashes, safe_path};
use crate::db;
use crate::services::webdav_space::account;
use crate::services::webdav_space::client::{ensure_collection, RemoteStore, WebdavClient};
use crate::services::webdav_space::identity;

const PROTOCOL: u32 = 2;
const MAX_PUSH_BATCH: usize = 100;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MvOp {
    op_id: String,
    kind: String,
    path: String,
    payload: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MvPackage {
    protocol: u32,
    vault_id: String,
    device_id: String,
    seq: i64,
    ops: Vec<MvOp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeviceState {
    protocol: u32,
    vault_id: String,
    device_id: String,
    latest_seq: i64,
    updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotFile {
    path: String,
    content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    protocol: u32,
    vault_id: String,
    created_at: String,
    files: Vec<SnapshotFile>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncSummary {
    pub uploaded: usize,
    pub pulled: usize,
    pub applied: usize,
    pub conflicts: usize,
    pub skipped: usize,
}

fn ops_root(vault_id: &str) -> String {
    format!("v2/{vault_id}/mv/ops")
}

fn device_root(vault_id: &str, device_id: &str) -> String {
    format!("{}/{device_id}", ops_root(vault_id))
}

fn aad(vault_id: &str, device_id: &str, seq: i64) -> String {
    format!("woo-mv-op-v1|{vault_id}|{device_id}|{seq}")
}

fn state_path(vault_id: &str, device_id: &str) -> String {
    format!("{}/state.json.enc", device_root(vault_id, device_id))
}

fn state_aad(vault_id: &str, device_id: &str) -> String {
    format!("woo-mv-state-v1|{vault_id}|{device_id}")
}

fn pull_key(device_id: &str) -> String {
    format!("pull_seq:{device_id}")
}

fn state_get(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT value FROM mv_sync_state WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .map_err(|error| format!("读取同步状态失败：{error}"))
}

fn state_set(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO mv_sync_state(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(|error| format!("写入同步状态失败：{error}"))?;
    Ok(())
}

fn next_seq(conn: &Connection) -> Result<i64, String> {
    Ok(state_get(conn, "op_seq")?
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(0)
        + 1)
}

fn pending_ops(conn: &Connection) -> Result<Vec<MvOp>, String> {
    let mut statement = conn
        .prepare(
            "SELECT op_id, kind, path, payload FROM mv_op
             WHERE uploaded = 0 ORDER BY created_at LIMIT ?1",
        )
        .map_err(|error| format!("读取待上传操作失败：{error}"))?;
    let rows = statement
        .query_map(params![MAX_PUSH_BATCH as i64], |row| {
            Ok(MvOp {
                op_id: row.get(0)?,
                kind: row.get(1)?,
                path: row.get(2)?,
                payload: row.get(3)?,
            })
        })
        .map_err(|error| format!("读取待上传操作失败：{error}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("读取待上传操作失败：{error}"))
}

fn mark_uploaded(conn: &Connection, ops: &[MvOp]) -> Result<(), String> {
    for op in ops {
        conn.execute(
            "UPDATE mv_op SET uploaded = 1 WHERE op_id = ?1",
            params![op.op_id],
        )
        .map_err(|error| format!("更新操作状态失败：{error}"))?;
    }
    Ok(())
}

async fn upload(
    store: &dyn RemoteStore,
    vault_id: &str,
    device_id: &str,
    vault_key: &[u8; 32],
    ops: &[MvOp],
    seq: i64,
) -> Result<(), String> {
    if ops.is_empty() {
        return Ok(());
    }
    let root = device_root(vault_id, device_id);
    ensure_collection(store, &root)
        .await
        .map_err(|error| error.to_string())?;
    let package = MvPackage {
        protocol: PROTOCOL,
        vault_id: vault_id.to_string(),
        device_id: device_id.to_string(),
        seq,
        ops: ops.to_vec(),
    };
    let plaintext = serde_json::to_vec(&package)
        .map_err(|error| format!("序列化 Markdown 操作失败：{error}"))?;
    let envelope = aes256_gcm_seal(
        &plaintext,
        vault_key,
        None,
        aad(vault_id, device_id, seq).as_bytes(),
    )?;
    let bytes =
        serde_json::to_vec(&envelope).map_err(|error| format!("序列化加密操作失败：{error}"))?;
    store
        .put(&format!("{root}/{seq:08}.json.enc"), &bytes, false)
        .await
        .map_err(|error| error.to_string())?;

    // state 文件是拉取端的水位门闩：其他设备只需读它，再按 seq 拉新增包，
    // 不需要每轮列举整个设备目录。
    let state = DeviceState {
        protocol: PROTOCOL,
        vault_id: vault_id.to_string(),
        device_id: device_id.to_string(),
        latest_seq: seq,
        updated_at: chrono::Utc::now().to_rfc3339(),
    };
    let state_plaintext =
        serde_json::to_vec(&state).map_err(|error| format!("序列化同步状态失败：{error}"))?;
    let state_envelope = aes256_gcm_seal(
        &state_plaintext,
        vault_key,
        None,
        state_aad(vault_id, device_id).as_bytes(),
    )?;
    let state_bytes = serde_json::to_vec(&state_envelope)
        .map_err(|error| format!("序列化加密同步状态失败：{error}"))?;
    store
        .put(&state_path(vault_id, device_id), &state_bytes, false)
        .await
        .map_err(|error| error.to_string())
}

async fn read_device_state(
    store: &dyn RemoteStore,
    vault_id: &str,
    device_id: &str,
    vault_key: &[u8; 32],
) -> Option<DeviceState> {
    let bytes = store
        .get(&state_path(vault_id, device_id))
        .await
        .ok()
        .flatten()?;
    let envelope: EncryptedEnvelope = serde_json::from_slice(&bytes).ok()?;
    let plaintext = aes256_gcm_open(
        &envelope,
        vault_key,
        state_aad(vault_id, device_id).as_bytes(),
    )
    .ok()?;
    let state: DeviceState = serde_json::from_slice(&plaintext).ok()?;
    if state.protocol != PROTOCOL
        || state.vault_id != vault_id
        || state.device_id != device_id
        || state.latest_seq <= 0
    {
        return None;
    }
    Some(state)
}

async fn read_package(
    store: &dyn RemoteStore,
    vault_id: &str,
    device_id: &str,
    seq: i64,
    vault_key: &[u8; 32],
) -> Option<MvPackage> {
    let path = format!("{}/{seq:08}.json.enc", device_root(vault_id, device_id));
    let bytes = store.get(&path).await.ok().flatten()?;
    let envelope: EncryptedEnvelope = serde_json::from_slice(&bytes).ok()?;
    let plaintext = aes256_gcm_open(
        &envelope,
        vault_key,
        aad(vault_id, device_id, seq).as_bytes(),
    )
    .ok()?;
    let package: MvPackage = serde_json::from_slice(&plaintext).ok()?;
    if package.protocol != PROTOCOL || package.vault_id != vault_id {
        return None;
    }
    Some(package)
}

async fn pull(
    store: &dyn RemoteStore,
    vault_id: &str,
    device_id: &str,
    vault_key: &[u8; 32],
) -> Result<Vec<MvPackage>, String> {
    let root = ops_root(vault_id);
    let devices = store.list(&root).await.map_err(|error| error.to_string())?;
    let mut packages = Vec::new();

    for device in devices {
        if !device.is_dir || device.name == device_id || device.name.starts_with('.') {
            continue;
        }
        let device_path = format!("{root}/{}", device.name);
        let watermark = db::with_db(|conn| state_get(conn, &pull_key(&device.name)))?
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(0);

        // 新布局：读设备 state，按水位只拉新增包。
        if let Some(state) = read_device_state(store, vault_id, &device.name, vault_key).await {
            if state.latest_seq <= watermark {
                continue;
            }
            let mut complete = true;
            for seq in (watermark + 1)..=state.latest_seq {
                match read_package(store, vault_id, &device.name, seq, vault_key).await {
                    Some(package) => packages.push(package),
                    None => {
                        complete = false;
                        break;
                    }
                }
            }
            if complete {
                continue;
            }
        }

        // 兼容旧空间/state 缺失/包缺失：回退到列目录。
        let files = store
            .list(&device_path)
            .await
            .map_err(|error| error.to_string())?;
        for file in files {
            if file.is_dir || !file.name.ends_with(".json.enc") {
                continue;
            }
            let Some(seq) = file.name.trim_end_matches(".json.enc").parse::<i64>().ok() else {
                continue;
            };
            if seq <= watermark {
                continue;
            }
            if let Some(package) = read_package(store, vault_id, &device.name, seq, vault_key).await
            {
                packages.push(package);
            }
        }
    }
    packages.sort_by(|left, right| {
        left.device_id
            .cmp(&right.device_id)
            .then(left.seq.cmp(&right.seq))
    });
    Ok(packages)
}

fn parse_strings(value: &serde_json::Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_blocks(value: &serde_json::Value) -> Vec<(String, String)> {
    value
        .as_object()
        .map(|map| {
            map.iter()
                .filter_map(|(hash, content)| {
                    content
                        .as_str()
                        .map(|content| (hash.clone(), content.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn conflict_copy(root: &Path, rel: &str, device_id: &str) -> Result<(), String> {
    let source = safe_path(root, rel)?;
    if !source.exists() {
        return Ok(());
    }
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S");
    let stem = rel.strip_suffix(".md").unwrap_or(rel);
    let conflict = format!("{stem}.conflict-{device_id}-{stamp}.md");
    let target = safe_path(root, &conflict)?;
    std::fs::copy(&source, &target).map_err(|error| format!("创建冲突副本失败：{error}"))?;
    Ok(())
}

fn apply_package(
    conn: &Connection,
    root: &Path,
    package: &MvPackage,
    summary: &mut SyncSummary,
) -> Result<(), String> {
    for op in &package.ops {
        let already: Option<String> = conn
            .query_row(
                "SELECT op_id FROM mv_applied_op WHERE op_id = ?1",
                params![op.op_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("读取已应用操作失败：{error}"))?;
        if already.is_some() {
            summary.skipped += 1;
            continue;
        }

        let value: serde_json::Value = serde_json::from_str(&op.payload)
            .map_err(|error| format!("解析远端操作失败：{error}"))?;
        let old_blocks = parse_strings(&value["oldBlocks"]);
        let new_blocks = parse_strings(&value["newBlocks"]);
        let contents = parse_blocks(&value["blocks"]);

        // 两端从同一批本地文件建立索引时，远端会发送 create_file，而本地
        // 文件内容其实完全一致。此时不应当制造冲突副本，直接复用本地内容。
        let expected_content = new_blocks
            .iter()
            .try_fold(String::new(), |mut output, hash| {
                let content = contents.iter().find(|(item, _)| item == hash)?.1.as_str();
                output.push_str(content);
                Some(output)
            });
        let same_content = expected_content.as_deref().is_some_and(|expected| {
            safe_path(root, &op.path)
                .ok()
                .and_then(|path| std::fs::read_to_string(path).ok())
                .is_some_and(|current| current == expected)
        });

        let result = match op.kind.as_str() {
            "create_file" | "replace_blocks" if same_content => {
                super::index_without_op(
                    conn,
                    &op.path,
                    expected_content.as_deref().unwrap_or_default(),
                )
            }
            "create_file" | "replace_blocks" => {
                match apply_remote_blocks(conn, root, &op.path, &old_blocks, &new_blocks, &contents)
                {
                    Ok(()) => Ok(()),
                    Err(_) => {
                        conflict_copy(root, &op.path, &package.device_id)?;
                        summary.conflicts += 1;
                        let local = read_block_hashes(conn, &op.path)?;
                        apply_remote_blocks(conn, root, &op.path, &local, &new_blocks, &contents)
                    }
                }
            }
            "delete_file" => match apply_remote_delete(conn, root, &op.path, &old_blocks) {
                Ok(()) => Ok(()),
                Err(_) => {
                    conflict_copy(root, &op.path, &package.device_id)?;
                    summary.conflicts += 1;
                    let local = read_block_hashes(conn, &op.path)?;
                    apply_remote_delete(conn, root, &op.path, &local)
                }
            },
            _ => Ok(()),
        };

        if let Err(error) = result {
            return Err(format!("应用远端操作失败（{}）：{error}", op.path));
        }
        conn.execute(
            "INSERT OR IGNORE INTO mv_applied_op(op_id, applied_at) VALUES (?1, ?2)",
            params![op.op_id, chrono::Utc::now().to_rfc3339()],
        )
        .map_err(|error| format!("记录已应用操作失败：{error}"))?;
        summary.applied += 1;
    }
    Ok(())
}

pub async fn sync_now(root: &Path) -> Result<SyncSummary, String> {
    db::with_db(super::ensure_schema)?;
    let account = account::configured_account()?
        .ok_or_else(|| "请先在同步空间里配置 WebDAV 账号".to_string())?;
    let identity = identity::configured_identity()?
        .ok_or_else(|| "请先在同步空间里加入或创建空间".to_string())?;
    let vault_key = identity::decode_vault_key(&identity)?;
    let client = WebdavClient::new(
        &account.endpoint,
        &account.username,
        &account.app_password,
        false,
        Duration::from_millis(300),
    )?;

    let mut summary = SyncSummary::default();
    let packages = pull(&client, &identity.vault_id, &identity.device_id, &vault_key).await?;
    summary.pulled = packages.len();
    if !packages.is_empty() {
        db::with_db(|conn| {
            for package in &packages {
                apply_package(conn, root, package, &mut summary)?;
                // 应用成功后才推进水位；中途失败时下次从头重试，
                // mv_applied_op 会跳过已经应用过的操作。
                let key = pull_key(&package.device_id);
                let previous = state_get(conn, &key)?
                    .and_then(|value| value.parse::<i64>().ok())
                    .unwrap_or(0);
                // 只推进连续水位。若中间包缺失，不能把水位跳到更大的 seq，
                // 否则缺口补回来时会被永久跳过。
                if package.seq == previous + 1 {
                    state_set(conn, &key, &package.seq.to_string())?;
                }
            }
            Ok::<(), String>(())
        })?;
    }

    loop {
        let (ops, seq) = db::with_db(|conn| -> Result<(Vec<MvOp>, i64), String> {
            let ops = pending_ops(conn)?;
            let seq = next_seq(conn)?;
            Ok((ops, seq))
        })?;
        if ops.is_empty() {
            break;
        }
        upload(
            &client,
            &identity.vault_id,
            &identity.device_id,
            &vault_key,
            &ops,
            seq,
        )
        .await?;
        let uploaded = ops.len();
        db::with_db(|conn| -> Result<(), String> {
            mark_uploaded(conn, &ops)?;
            state_set(conn, "op_seq", &seq.to_string())
        })?;
        summary.uploaded += uploaded;
        if uploaded < MAX_PUSH_BATCH {
            break;
        }
    }

    Ok(summary)
}

fn snapshot_path(vault_id: &str) -> String {
    format!("v2/{vault_id}/mv/snapshot.json.enc")
}

pub async fn snapshot_create(root: &Path) -> Result<usize, String> {
    let account = account::configured_account()?
        .ok_or_else(|| "请先在同步空间里配置 WebDAV 账号".to_string())?;
    let identity = identity::configured_identity()?
        .ok_or_else(|| "请先在同步空间里加入或创建空间".to_string())?;
    let vault_key = identity::decode_vault_key(&identity)?;
    let client = WebdavClient::new(
        &account.endpoint,
        &account.username,
        &account.app_password,
        false,
        Duration::from_millis(300),
    )?;

    let mut files = Vec::new();
    super::collect_markdown_files(root, root, &mut files)?;
    let mut snapshot_files = Vec::with_capacity(files.len());
    for path in files {
        let rel = super::relative_path(root, &path)?;
        let content = std::fs::read_to_string(&path)
            .map_err(|error| format!("读取文件失败 {}：{error}", path.display()))?;
        snapshot_files.push(SnapshotFile { path: rel, content });
    }
    let snapshot = Snapshot {
        protocol: PROTOCOL,
        vault_id: identity.vault_id.clone(),
        created_at: chrono::Utc::now().to_rfc3339(),
        files: snapshot_files,
    };
    let plaintext =
        serde_json::to_vec(&snapshot).map_err(|error| format!("序列化快照失败：{error}"))?;
    let envelope = aes256_gcm_seal(
        &plaintext,
        &vault_key,
        None,
        format!("woo-mv-snapshot-v1|{}", identity.vault_id).as_bytes(),
    )?;
    let bytes =
        serde_json::to_vec(&envelope).map_err(|error| format!("序列化加密快照失败：{error}"))?;
    ensure_collection(&client, &format!("v2/{}/mv", identity.vault_id))
        .await
        .map_err(|error| error.to_string())?;
    client
        .put(&snapshot_path(&identity.vault_id), &bytes, false)
        .await
        .map_err(|error| error.to_string())?;
    Ok(snapshot.files.len())
}

pub async fn snapshot_restore(root: &Path) -> Result<usize, String> {
    let account = account::configured_account()?
        .ok_or_else(|| "请先在同步空间里配置 WebDAV 账号".to_string())?;
    let identity = identity::configured_identity()?
        .ok_or_else(|| "请先在同步空间里加入或创建空间".to_string())?;
    let vault_key = identity::decode_vault_key(&identity)?;
    let client = WebdavClient::new(
        &account.endpoint,
        &account.username,
        &account.app_password,
        false,
        Duration::from_millis(300),
    )?;
    let Some(bytes) = client
        .get(&snapshot_path(&identity.vault_id))
        .await
        .map_err(|error| error.to_string())?
    else {
        return Err("云端还没有快照".to_string());
    };
    let envelope: EncryptedEnvelope =
        serde_json::from_slice(&bytes).map_err(|error| format!("解析快照失败：{error}"))?;
    let plaintext = aes256_gcm_open(
        &envelope,
        &vault_key,
        format!("woo-mv-snapshot-v1|{}", identity.vault_id).as_bytes(),
    )
    .map_err(|_| "快照解密失败".to_string())?;
    let snapshot: Snapshot =
        serde_json::from_slice(&plaintext).map_err(|error| format!("解析快照内容失败：{error}"))?;
    if snapshot.protocol != PROTOCOL || snapshot.vault_id != identity.vault_id {
        return Err("快照不属于当前同步空间".to_string());
    }

    let mut restored = 0usize;
    for file in &snapshot.files {
        let target = super::safe_path(root, &file.path)?;
        if let Ok(existing) = std::fs::read_to_string(&target) {
            if existing != file.content {
                conflict_copy(root, &file.path, "snapshot")?;
            }
        }
        std::fs::write(&target, &file.content)
            .map_err(|error| format!("写入快照文件失败：{error}"))?;
        db::with_db(|conn| super::index_without_op(conn, &file.path, &file.content))?;
        restored += 1;
    }
    Ok(restored)
}
