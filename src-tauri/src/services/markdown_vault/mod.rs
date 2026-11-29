//! 原生 Markdown 文件库：块切分、索引、读写与（桌面端）迁移。
//!
//! 本地 `.md` 是事实源，SQLite 只保存块与索引；本模块不改变现有 WebDAV 同步。

pub mod blocks;
pub mod pairing;
pub mod recovery;
pub mod sync;

#[cfg(desktop)]
pub mod migrate;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use once_cell::sync::Lazy;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

pub use blocks::{block_hashes, content_hash, diff_block_hashes, join_blocks, split_blocks, Block};

const SCHEMA_SQL: &str = "
CREATE TABLE IF NOT EXISTS mv_file (
    path         TEXT PRIMARY KEY,
    content_hash TEXT NOT NULL,
    size_bytes   INTEGER NOT NULL,
    block_count  INTEGER NOT NULL,
    deleted      INTEGER NOT NULL DEFAULT 0,
    updated_at   TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS mv_block (
    hash        TEXT PRIMARY KEY,
    content     TEXT NOT NULL,
    plain_bytes INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS mv_file_block (
    path       TEXT NOT NULL,
    position   INTEGER NOT NULL,
    block_hash TEXT NOT NULL,
    PRIMARY KEY (path, position)
);
CREATE TABLE IF NOT EXISTS mv_op (
    op_id      TEXT PRIMARY KEY,
    kind       TEXT NOT NULL,
    path       TEXT NOT NULL,
    payload    TEXT NOT NULL,
    created_at TEXT NOT NULL,
    uploaded   INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS mv_applied_op (
    op_id      TEXT PRIMARY KEY,
    applied_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS mv_sync_state (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_mv_file_block_hash ON mv_file_block(block_hash);
CREATE INDEX IF NOT EXISTS idx_mv_op_uploaded ON mv_op(uploaded, created_at);
";

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub root: String,
    pub files: usize,
    pub blocks: usize,
    pub changed: usize,
    pub removed: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteSummary {
    pub path: String,
    pub size_bytes: i64,
    pub content_hash: String,
    pub block_count: usize,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedNote {
    pub note: NoteSummary,
    pub old_hash: Option<String>,
    pub new_hash: String,
    pub block_count: usize,
    pub changes: usize,
}

struct IndexedFile {
    old_hash: Option<String>,
    old_blocks: Vec<String>,
    new_blocks: Vec<String>,
    new_contents: Vec<(String, String)>,
    block_count: usize,
}

pub(crate) fn ensure_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(SCHEMA_SQL)
        .map_err(|error| format!("初始化 Markdown 索引表失败：{error}"))
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "md" | "markdown" | "mdown" | "mkd" | "txt"
            )
        })
        .unwrap_or(false)
}

pub(crate) fn collect_markdown_files(
    _root: &Path,
    dir: &Path,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|error| format!("读取目录失败 {}：{error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("读取目录项失败：{error}"))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            if name == "node_modules" || name == "attachments" {
                continue;
            }
            collect_markdown_files(dir, &path, out)?;
        } else if path.is_file() && is_markdown(&path) {
            out.push(path);
        }
    }
    Ok(())
}

pub(crate) fn relative_path(root: &Path, path: &Path) -> Result<String, String> {
    path.strip_prefix(root)
        .map(|value| value.to_string_lossy().replace('\\', "/"))
        .map_err(|_| format!("文件不在 vault 目录内：{}", path.display()))
}

/// 把前端传入的相对路径限制在 vault 根目录内，并创建父目录。
pub fn safe_path(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let normalized = rel.replace('\\', "/");
    let normalized = normalized.trim_start_matches("./");
    if normalized.is_empty() || normalized.starts_with('/') || normalized.contains("..") {
        return Err("路径无效".to_string());
    }
    let root_canon = root
        .canonicalize()
        .map_err(|error| format!("vault 目录不存在：{error}"))?;
    let path = root_canon.join(&normalized);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建目录失败：{error}"))?;
        let parent_canon = parent
            .canonicalize()
            .map_err(|error| format!("解析目录失败：{error}"))?;
        if !parent_canon.starts_with(&root_canon) {
            return Err("路径越出 vault 目录".to_string());
        }
    }
    Ok(path)
}

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "文件路径没有父目录".to_string())?;
    let temp = parent.join(format!(".woo-{}.tmp", uuid::Uuid::new_v4()));
    fs::write(&temp, content).map_err(|error| format!("写入临时文件失败：{error}"))?;
    #[cfg(windows)]
    if path.exists() {
        fs::remove_file(path).map_err(|error| format!("替换旧文件失败：{error}"))?;
    }
    fs::rename(&temp, path).map_err(|error| {
        let _ = fs::remove_file(&temp);
        format!("替换文件失败：{error}")
    })
}

fn old_content_hash(conn: &Connection, rel: &str) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT content_hash FROM mv_file WHERE path = ?1",
        params![rel],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .map_err(|error| format!("读取文件索引失败：{error}"))
}

pub(crate) fn read_block_hashes(conn: &Connection, rel: &str) -> Result<Vec<String>, String> {
    let mut statement = conn
        .prepare("SELECT block_hash FROM mv_file_block WHERE path = ?1 ORDER BY position")
        .map_err(|error| format!("读取块索引失败：{error}"))?;
    let rows = statement
        .query_map(params![rel], |row| row.get::<_, String>(0))
        .map_err(|error| format!("读取块索引失败：{error}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("读取块索引失败：{error}"))
}

fn write_file_index(conn: &Connection, rel: &str, content: &str) -> Result<IndexedFile, String> {
    let old_hash = old_content_hash(conn, rel)?;
    let old_blocks = read_block_hashes(conn, rel)?;
    let hash = content_hash(content);
    let blocks = split_blocks(content);
    let new_blocks = block_hashes(&blocks);
    let timestamp = now();

    let old_set: HashSet<String> = old_blocks.iter().cloned().collect();
    let mut seen = HashSet::new();
    let mut new_contents = Vec::new();
    for block in &blocks {
        if old_set.contains(&block.hash) || !seen.insert(block.hash.clone()) {
            continue;
        }
        new_contents.push((block.hash.clone(), block.text.clone()));
    }

    conn.execute(
        "INSERT INTO mv_file(path, content_hash, size_bytes, block_count, deleted, updated_at)
         VALUES (?1, ?2, ?3, ?4, 0, ?5)
         ON CONFLICT(path) DO UPDATE SET
           content_hash = excluded.content_hash,
           size_bytes = excluded.size_bytes,
           block_count = excluded.block_count,
           deleted = 0,
           updated_at = excluded.updated_at",
        params![
            rel,
            hash,
            content.len() as i64,
            blocks.len() as i64,
            timestamp
        ],
    )
    .map_err(|error| format!("写入文件索引失败：{error}"))?;

    conn.execute("DELETE FROM mv_file_block WHERE path = ?1", params![rel])
        .map_err(|error| format!("清理旧块索引失败：{error}"))?;

    for (position, block) in blocks.iter().enumerate() {
        conn.execute(
            "INSERT INTO mv_block(hash, content, plain_bytes)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(hash) DO NOTHING",
            params![block.hash, block.text, block.text.len() as i64],
        )
        .map_err(|error| format!("写入块索引失败：{error}"))?;
        conn.execute(
            "INSERT INTO mv_file_block(path, position, block_hash) VALUES (?1, ?2, ?3)",
            params![rel, position as i64, block.hash],
        )
        .map_err(|error| format!("写入文件块索引失败：{error}"))?;
    }

    Ok(IndexedFile {
        old_hash,
        old_blocks,
        new_blocks,
        new_contents,
        block_count: blocks.len(),
    })
}

fn insert_op(
    conn: &Connection,
    kind: &str,
    rel: &str,
    payload: serde_json::Value,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO mv_op(op_id, kind, path, payload, created_at, uploaded)
         VALUES (?1, ?2, ?3, ?4, ?5, 0)",
        params![
            format!("mv-{}", uuid::Uuid::new_v4()),
            kind,
            rel,
            payload.to_string(),
            now()
        ],
    )
    .map_err(|error| format!("写入本地操作队列失败：{error}"))?;
    Ok(())
}

fn record_op(conn: &Connection, rel: &str, indexed: &IndexedFile) -> Result<(), String> {
    let kind = if indexed.old_blocks.is_empty() && indexed.new_blocks.is_empty() {
        return Ok(());
    } else if indexed.old_blocks.is_empty() {
        "create_file"
    } else if indexed.new_blocks.is_empty() {
        // 文件仍存在，只是被清空；不能当作删除，否则另一端会删掉文件。
        "replace_blocks"
    } else {
        "replace_blocks"
    };

    let mut block_map = serde_json::Map::new();
    for (hash, text) in &indexed.new_contents {
        block_map.insert(hash.clone(), serde_json::Value::String(text.clone()));
    }
    insert_op(
        conn,
        kind,
        rel,
        serde_json::json!({
            "path": rel,
            "oldBlocks": indexed.old_blocks.clone(),
            "newBlocks": indexed.new_blocks.clone(),
            "blocks": block_map,
        }),
    )
}

fn record_delete_op(conn: &Connection, rel: &str) -> Result<(), String> {
    let old_blocks = read_block_hashes(conn, rel)?;
    if old_blocks.is_empty() {
        return Ok(());
    }
    insert_op(
        conn,
        "delete_file",
        rel,
        serde_json::json!({
            "path": rel,
            "oldBlocks": old_blocks,
            "newBlocks": [],
            "blocks": {},
        }),
    )
}

fn note_summary(conn: &Connection, rel: &str) -> Result<NoteSummary, String> {
    conn.query_row(
        "SELECT path, size_bytes, content_hash, block_count, updated_at
         FROM mv_file WHERE path = ?1",
        params![rel],
        |row| {
            Ok(NoteSummary {
                path: row.get(0)?,
                size_bytes: row.get(1)?,
                content_hash: row.get(2)?,
                block_count: row.get::<_, i64>(3)? as usize,
                updated_at: row.get(4)?,
            })
        },
    )
    .map_err(|error| format!("读取文件索引失败：{error}"))
}

pub fn scan_vault(conn: &Connection, root: &Path) -> Result<ScanSummary, String> {
    ensure_schema(conn)?;
    if !root.is_dir() {
        return Err("请选择一个存在的 Markdown 文件夹".to_string());
    }

    // 索引表使用相对路径作为主键；切换根目录时必须清空旧索引，避免不同
    // vault 中同名文件互相覆盖，也避免把旧 vault 的操作推到新空间。
    let root_key = root
        .canonicalize()
        .map_err(|error| format!("解析 vault 目录失败：{error}"))?
        .to_string_lossy()
        .to_string();
    let previous_root: Option<String> = conn
        .query_row(
            "SELECT value FROM mv_sync_state WHERE key = 'vault_root'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("读取 vault 根目录失败：{error}"))?;
    if previous_root.as_deref() != Some(root_key.as_str()) {
        conn.execute("DELETE FROM mv_file_block", [])
            .map_err(|error| format!("清理旧文件块索引失败：{error}"))?;
        conn.execute("DELETE FROM mv_file", [])
            .map_err(|error| format!("清理旧文件索引失败：{error}"))?;
        conn.execute("DELETE FROM mv_block", [])
            .map_err(|error| format!("清理旧内容块失败：{error}"))?;
        conn.execute("DELETE FROM mv_op", [])
            .map_err(|error| format!("清理旧操作队列失败：{error}"))?;
        conn.execute("DELETE FROM mv_applied_op", [])
            .map_err(|error| format!("清理旧应用记录失败：{error}"))?;
        conn.execute("DELETE FROM mv_sync_state", [])
            .map_err(|error| format!("清理旧同步状态失败：{error}"))?;
        conn.execute(
            "INSERT INTO mv_sync_state(key, value) VALUES ('vault_root', ?1)",
            params![root_key],
        )
        .map_err(|error| format!("记录 vault 根目录失败：{error}"))?;
    }

    let mut files = Vec::new();
    collect_markdown_files(root, root, &mut files)?;

    let mut summary = ScanSummary {
        root: root.to_string_lossy().to_string(),
        ..Default::default()
    };
    let mut seen = HashSet::new();

    for path in files {
        let rel = relative_path(root, &path)?;
        seen.insert(rel.clone());
        let content = fs::read_to_string(&path)
            .map_err(|error| format!("读取文件失败 {}：{error}", path.display()))?;
        let hash = content_hash(&content);
        let previous = old_content_hash(conn, &rel)?;
        summary.files += 1;
        if previous.as_deref() == Some(hash.as_str()) {
            summary.skipped += 1;
            continue;
        }
        let indexed = write_file_index(conn, &rel, &content)?;
        record_op(conn, &rel, &indexed)?;
        summary.changed += 1;
    }

    let indexed_paths: Vec<String> = {
        let mut statement = conn
            .prepare("SELECT path FROM mv_file WHERE deleted = 0")
            .map_err(|error| format!("读取索引失败：{error}"))?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|error| format!("读取索引失败：{error}"))?;
        rows.filter_map(Result::ok).collect()
    };

    for rel in indexed_paths {
        if !seen.contains(&rel) {
            record_delete_op(conn, &rel)?;
            conn.execute(
                "UPDATE mv_file SET deleted = 1, updated_at = ?1 WHERE path = ?2",
                params![now(), rel],
            )
            .map_err(|error| format!("标记文件删除失败：{error}"))?;
            summary.removed += 1;
        }
    }

    summary.blocks = conn
        .query_row("SELECT COUNT(*) FROM mv_file_block", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|value| value as usize)
        .unwrap_or(0);

    Ok(summary)
}

pub fn list_notes(conn: &Connection) -> Result<Vec<NoteSummary>, String> {
    ensure_schema(conn)?;
    let mut statement = conn
        .prepare(
            "SELECT path, size_bytes, content_hash, block_count, updated_at
             FROM mv_file WHERE deleted = 0 ORDER BY path",
        )
        .map_err(|error| format!("读取索引失败：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok(NoteSummary {
                path: row.get(0)?,
                size_bytes: row.get(1)?,
                content_hash: row.get(2)?,
                block_count: row.get::<_, i64>(3)? as usize,
                updated_at: row.get(4)?,
            })
        })
        .map_err(|error| format!("读取索引失败：{error}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("读取索引失败：{error}"))
}

pub fn read_note(root: &Path, rel: &str) -> Result<String, String> {
    let path = safe_path(root, rel)?;
    fs::read_to_string(&path).map_err(|error| format!("读取文件失败：{error}"))
}

pub fn save_note(
    conn: &Connection,
    root: &Path,
    rel: &str,
    content: &str,
) -> Result<SavedNote, String> {
    ensure_schema(conn)?;
    let path = safe_path(root, rel)?;
    write_atomic(&path, content)?;

    let indexed = write_file_index(conn, rel, content)?;
    record_op(conn, rel, &indexed)?;
    let new_hash = content_hash(content);
    let changes = diff_block_hashes(&indexed.old_blocks, &indexed.new_blocks).len();

    Ok(SavedNote {
        note: note_summary(conn, rel)?,
        old_hash: indexed.old_hash,
        new_hash,
        block_count: indexed.block_count,
        changes,
    })
}

pub fn create_note(
    conn: &Connection,
    root: &Path,
    rel: &str,
    content: &str,
) -> Result<SavedNote, String> {
    ensure_schema(conn)?;
    let path = safe_path(root, rel)?;
    if path.exists() {
        return Err("同名文件已存在".to_string());
    }
    save_note(conn, root, rel, content)
}

pub fn rename_note(
    conn: &Connection,
    root: &Path,
    from: &str,
    to: &str,
) -> Result<NoteSummary, String> {
    ensure_schema(conn)?;
    if from == to {
        return note_summary(conn, from);
    }
    let source = safe_path(root, from)?;
    let target = safe_path(root, to)?;
    if !source.is_file() {
        return Err("要重命名的文件不存在".to_string());
    }
    if target.exists() {
        return Err("目标文件已存在".to_string());
    }

    let content = fs::read_to_string(&source).map_err(|error| format!("读取文件失败：{error}"))?;
    record_delete_op(conn, from)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建目录失败：{error}"))?;
    }
    fs::rename(&source, &target).map_err(|error| format!("重命名文件失败：{error}"))?;

    conn.execute(
        "UPDATE mv_file SET deleted = 1, updated_at = ?1 WHERE path = ?2",
        params![now(), from],
    )
    .map_err(|error| format!("更新旧文件索引失败：{error}"))?;
    conn.execute("DELETE FROM mv_file_block WHERE path = ?1", params![from])
        .map_err(|error| format!("清理旧文件块索引失败：{error}"))?;

    let indexed = write_file_index(conn, to, &content)?;
    record_op(conn, to, &indexed)?;
    note_summary(conn, to)
}

pub fn trash_note(conn: &Connection, root: &Path, rel: &str) -> Result<(), String> {
    ensure_schema(conn)?;
    let source = safe_path(root, rel)?;
    if !source.is_file() {
        return Err("要删除的文件不存在".to_string());
    }

    record_delete_op(conn, rel)?;
    let root_key = root
        .canonicalize()
        .map_err(|error| format!("解析 vault 目录失败：{error}"))?;
    let trash_dir = root_key.join(".woo").join("trash");
    fs::create_dir_all(&trash_dir).map_err(|error| format!("创建回收站失败：{error}"))?;
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S");
    let file_name = Path::new(rel)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("note.md");
    let target = trash_dir.join(format!("{stamp}-{}-{file_name}", uuid::Uuid::new_v4()));
    fs::rename(&source, &target).map_err(|error| format!("移入回收站失败：{error}"))?;

    conn.execute(
        "UPDATE mv_file SET deleted = 1, updated_at = ?1 WHERE path = ?2",
        params![now(), rel],
    )
    .map_err(|error| format!("标记文件删除失败：{error}"))?;
    conn.execute("DELETE FROM mv_file_block WHERE path = ?1", params![rel])
        .map_err(|error| format!("清理文件块索引失败：{error}"))?;
    Ok(())
}

fn join_block_hashes(conn: &Connection, hashes: &[String]) -> Result<String, String> {
    let mut output = String::new();
    for hash in hashes {
        let content: String = conn
            .query_row(
                "SELECT content FROM mv_block WHERE hash = ?1",
                params![hash],
                |row| row.get(0),
            )
            .map_err(|error| format!("缺少内容块 {hash}：{error}"))?;
        output.push_str(&content);
    }
    Ok(output)
}

/// 应用远端块列表；本地块与 `old_blocks` 不一致时返回错误，由调用方建冲突副本。
pub fn apply_remote_blocks(
    conn: &Connection,
    root: &Path,
    rel: &str,
    old_blocks: &[String],
    new_blocks: &[String],
    contents: &[(String, String)],
) -> Result<(), String> {
    ensure_schema(conn)?;
    let local_blocks = read_block_hashes(conn, rel)?;
    if local_blocks != old_blocks {
        return Err("本地块已变化".to_string());
    }

    for (hash, content) in contents {
        conn.execute(
            "INSERT INTO mv_block(hash, content, plain_bytes)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(hash) DO NOTHING",
            params![hash, content, content.len() as i64],
        )
        .map_err(|error| format!("写入远端内容块失败：{error}"))?;
    }

    let joined = join_block_hashes(conn, new_blocks)?;
    let path = safe_path(root, rel)?;
    write_atomic(&path, &joined)?;

    conn.execute("DELETE FROM mv_file_block WHERE path = ?1", params![rel])
        .map_err(|error| format!("更新块索引失败：{error}"))?;
    for (position, hash) in new_blocks.iter().enumerate() {
        conn.execute(
            "INSERT INTO mv_file_block(path, position, block_hash) VALUES (?1, ?2, ?3)",
            params![rel, position as i64, hash],
        )
        .map_err(|error| format!("更新块索引失败：{error}"))?;
    }
    conn.execute(
        "INSERT INTO mv_file(path, content_hash, size_bytes, block_count, deleted, updated_at)
         VALUES (?1, ?2, ?3, ?4, 0, ?5)
         ON CONFLICT(path) DO UPDATE SET
           content_hash = excluded.content_hash,
           size_bytes = excluded.size_bytes,
           block_count = excluded.block_count,
           deleted = 0,
           updated_at = excluded.updated_at",
        params![
            rel,
            content_hash(&joined),
            joined.len() as i64,
            new_blocks.len() as i64,
            now()
        ],
    )
    .map_err(|error| format!("更新文件索引失败：{error}"))?;
    Ok(())
}

pub fn apply_remote_delete(
    conn: &Connection,
    root: &Path,
    rel: &str,
    old_blocks: &[String],
) -> Result<(), String> {
    ensure_schema(conn)?;
    let local_blocks = read_block_hashes(conn, rel)?;
    if !old_blocks.is_empty() && local_blocks != old_blocks {
        return Err("本地块已变化".to_string());
    }
    if let Ok(path) = safe_path(root, rel) {
        let _ = fs::remove_file(path);
    }
    conn.execute("DELETE FROM mv_file_block WHERE path = ?1", params![rel])
        .map_err(|error| format!("删除块索引失败：{error}"))?;
    conn.execute(
        "UPDATE mv_file SET deleted = 1, updated_at = ?1 WHERE path = ?2",
        params![now(), rel],
    )
    .map_err(|error| format!("标记文件删除失败：{error}"))?;
    Ok(())
}

static WATCH_RUNNING: AtomicBool = AtomicBool::new(false);
static WATCH_ROOT: Lazy<Mutex<Option<PathBuf>>> = Lazy::new(|| Mutex::new(None));

/// 后台轮询索引：文件系统监听在移动端不可靠，用 3 秒轮询兜底。
pub fn watch_start(root: &Path) -> Result<(), String> {
    if !root.is_dir() {
        return Err("请选择一个存在的 Markdown 文件夹".to_string());
    }
    if WATCH_RUNNING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    *WATCH_ROOT.lock().unwrap() = Some(root.to_path_buf());
    let root = root.to_path_buf();
    std::thread::spawn(move || {
        while WATCH_RUNNING.load(Ordering::SeqCst) {
            if let Err(error) = crate::db::with_db(|conn| scan_vault(conn, &root)) {
                log::warn!("[Markdown] 轮询索引失败：{error}");
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
    Ok(())
}

pub fn watch_stop() {
    WATCH_RUNNING.store(false, Ordering::SeqCst);
}

pub fn watch_root() -> Option<PathBuf> {
    WATCH_ROOT.lock().ok().and_then(|value| value.clone())
}

pub fn watch_running() -> bool {
    WATCH_RUNNING.load(Ordering::SeqCst)
}

/// 只更新本地索引，不生成同步操作；用于快照恢复。
pub(crate) fn index_without_op(conn: &Connection, rel: &str, content: &str) -> Result<(), String> {
    ensure_schema(conn)?;
    write_file_index(conn, rel, content)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn temp_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!("woo-mv-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn indexed_round_trip() {
        let source = "# 标题\n\n第一段。\n\n- a\n- b\n";
        assert_eq!(join_blocks(&split_blocks(source)), source);
    }

    #[test]
    fn rejects_path_escape() {
        let root = std::env::temp_dir();
        assert!(safe_path(&root, "../etc/passwd").is_err());
        assert!(safe_path(&root, "/etc/passwd").is_err());
    }

    #[test]
    fn records_block_payload_and_applies_remote() {
        let conn = Connection::open_in_memory().unwrap();
        ensure_schema(&conn).unwrap();
        let root = temp_root();
        let rel = "note.md";
        fs::write(root.join(rel), "# 标题\n\n第一段。\n").unwrap();

        let indexed = write_file_index(&conn, rel, "# 标题\n\n第一段。\n").unwrap();
        record_op(&conn, rel, &indexed).unwrap();

        let payload: String = conn
            .query_row("SELECT payload FROM mv_op LIMIT 1", [], |row| row.get(0))
            .unwrap();
        let value: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(value["newBlocks"].as_array().unwrap().len(), 2);
        assert!(!value["blocks"].as_object().unwrap().is_empty());

        let old_blocks: Vec<String> = value["oldBlocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item.as_str().unwrap().to_string())
            .collect();
        let new_blocks: Vec<String> = value["newBlocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item.as_str().unwrap().to_string())
            .collect();
        let mut contents = Vec::new();
        for (hash, content) in value["blocks"].as_object().unwrap() {
            contents.push((hash.clone(), content.as_str().unwrap().to_string()));
        }

        conn.execute("DELETE FROM mv_file_block", []).unwrap();
        apply_remote_blocks(&conn, &root, rel, &old_blocks, &new_blocks, &contents).unwrap();
        assert_eq!(
            fs::read_to_string(root.join(rel)).unwrap(),
            "# 标题\n\n第一段。\n"
        );
    }
}
