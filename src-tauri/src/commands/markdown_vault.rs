//! 原生 Markdown 文件库命令。
//!
//! 0.9.0 只提供本地索引/读写/迁移，不改变现有 WebDAV 同步。

use std::path::Path;

use crate::commands::CommandResult;
use crate::db;
use crate::services::markdown_vault;

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultScan")]
pub async fn markdown_vault_scan(
    root: String,
) -> Result<CommandResult<markdown_vault::ScanSummary>, String> {
    let result = db::with_db(|conn| markdown_vault::scan_vault(conn, Path::new(&root)));
    Ok(match result {
        Ok(summary) => CommandResult::success(summary),
        Err(error) => CommandResult::error(&error),
    })
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultList")]
pub async fn markdown_vault_list() -> Result<CommandResult<Vec<markdown_vault::NoteSummary>>, String>
{
    let result = db::with_db(markdown_vault::list_notes);
    Ok(match result {
        Ok(notes) => CommandResult::success(notes),
        Err(error) => CommandResult::error(&error),
    })
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultRead")]
pub async fn markdown_vault_read(
    root: String,
    note_path: String,
) -> Result<CommandResult<String>, String> {
    Ok(
        match markdown_vault::read_note(Path::new(&root), &note_path) {
            Ok(content) => CommandResult::success(content),
            Err(error) => CommandResult::error(&error),
        },
    )
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultSave")]
pub async fn markdown_vault_save(
    root: String,
    note_path: String,
    content: String,
) -> Result<CommandResult<markdown_vault::SavedNote>, String> {
    let result =
        db::with_db(|conn| markdown_vault::save_note(conn, Path::new(&root), &note_path, &content));
    Ok(match result {
        Ok(saved) => CommandResult::success(saved),
        Err(error) => CommandResult::error(&error),
    })
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultCreate")]
pub async fn markdown_vault_create(
    root: String,
    note_path: String,
    content: Option<String>,
) -> Result<CommandResult<markdown_vault::SavedNote>, String> {
    let result = db::with_db(|conn| {
        markdown_vault::create_note(
            conn,
            Path::new(&root),
            &note_path,
            content.as_deref().unwrap_or(""),
        )
    });
    Ok(match result {
        Ok(saved) => CommandResult::success(saved),
        Err(error) => CommandResult::error(&error),
    })
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultRename")]
pub async fn markdown_vault_rename(
    root: String,
    from_path: String,
    to_path: String,
) -> Result<CommandResult<markdown_vault::NoteSummary>, String> {
    let result = db::with_db(|conn| {
        markdown_vault::rename_note(conn, Path::new(&root), &from_path, &to_path)
    });
    Ok(match result {
        Ok(note) => CommandResult::success(note),
        Err(error) => CommandResult::error(&error),
    })
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultTrash")]
pub async fn markdown_vault_trash(
    root: String,
    note_path: String,
) -> Result<CommandResult<()>, String> {
    let result = db::with_db(|conn| markdown_vault::trash_note(conn, Path::new(&root), &note_path));
    Ok(match result {
        Ok(()) => CommandResult::success(()),
        Err(error) => CommandResult::error(&error),
    })
}

#[cfg(desktop)]
#[tauri::command(rename_all = "camelCase", rename = "markdownVaultMigratePreview")]
pub async fn markdown_vault_migrate_preview(
    target: String,
) -> Result<CommandResult<markdown_vault::migrate::MigratePreview>, String> {
    let result = db::with_db(|conn| markdown_vault::migrate::preview(conn, Path::new(&target)));
    Ok(match result {
        Ok(preview) => CommandResult::success(preview),
        Err(error) => CommandResult::error(&error),
    })
}

#[cfg(desktop)]
#[tauri::command(rename_all = "camelCase", rename = "markdownVaultMigrate")]
pub async fn markdown_vault_migrate(
    target: String,
    overwrite: Option<bool>,
) -> Result<CommandResult<markdown_vault::migrate::MigrateReport>, String> {
    let result = db::with_db(|conn| {
        markdown_vault::migrate::execute(conn, Path::new(&target), overwrite.unwrap_or(false))
    });
    Ok(match result {
        Ok(report) => CommandResult::success(report),
        Err(error) => CommandResult::error(&error),
    })
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkdownWatchStatus {
    pub running: bool,
    pub root: Option<String>,
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultWatchStart")]
pub async fn markdown_vault_watch_start(
    root: String,
) -> Result<CommandResult<MarkdownWatchStatus>, String> {
    Ok(match markdown_vault::watch_start(Path::new(&root)) {
        Ok(()) => CommandResult::success(MarkdownWatchStatus {
            running: true,
            root: Some(root),
        }),
        Err(error) => CommandResult::error(&error),
    })
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultWatchStop")]
pub async fn markdown_vault_watch_stop() -> Result<CommandResult<MarkdownWatchStatus>, String> {
    markdown_vault::watch_stop();
    Ok(CommandResult::success(MarkdownWatchStatus {
        running: false,
        root: None,
    }))
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultWatchStatus")]
pub async fn markdown_vault_watch_status() -> Result<CommandResult<MarkdownWatchStatus>, String> {
    Ok(CommandResult::success(MarkdownWatchStatus {
        running: markdown_vault::watch_running(),
        root: markdown_vault::watch_root().map(|path| path.to_string_lossy().to_string()),
    }))
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultSyncNow")]
pub async fn markdown_vault_sync_now(
    root: String,
) -> Result<CommandResult<markdown_vault::sync::SyncSummary>, String> {
    Ok(
        match markdown_vault::sync::sync_now(Path::new(&root)).await {
            Ok(summary) => CommandResult::success(summary),
            Err(error) => CommandResult::error(&error),
        },
    )
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultRecoveryGenerate")]
pub async fn markdown_vault_recovery_generate(
) -> Result<CommandResult<markdown_vault::recovery::RecoveryGenerated>, String> {
    Ok(match markdown_vault::recovery::generate().await {
        Ok(value) => CommandResult::success(value),
        Err(error) => CommandResult::error(&error),
    })
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultRecoveryRestore")]
pub async fn markdown_vault_recovery_restore(
    code: String,
) -> Result<CommandResult<markdown_vault::recovery::RecoveryRestored>, String> {
    Ok(match markdown_vault::recovery::restore(&code).await {
        Ok(value) => CommandResult::success(value),
        Err(error) => CommandResult::error(&error),
    })
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultSnapshotCreate")]
pub async fn markdown_vault_snapshot_create(root: String) -> Result<CommandResult<usize>, String> {
    Ok(
        match markdown_vault::sync::snapshot_create(Path::new(&root)).await {
            Ok(count) => CommandResult::success(count),
            Err(error) => CommandResult::error(&error),
        },
    )
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultSnapshotRestore")]
pub async fn markdown_vault_snapshot_restore(root: String) -> Result<CommandResult<usize>, String> {
    Ok(
        match markdown_vault::sync::snapshot_restore(Path::new(&root)).await {
            Ok(count) => CommandResult::success(count),
            Err(error) => CommandResult::error(&error),
        },
    )
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultPairingCreate")]
pub async fn markdown_vault_pairing_create(
) -> Result<CommandResult<markdown_vault::pairing::PairingCreated>, String> {
    Ok(match markdown_vault::pairing::create() {
        Ok(value) => CommandResult::success(value),
        Err(error) => CommandResult::error(&error),
    })
}

#[tauri::command(rename_all = "camelCase", rename = "markdownVaultPairingImport")]
pub async fn markdown_vault_pairing_import(
    payload: String,
) -> Result<CommandResult<markdown_vault::recovery::RecoveryRestored>, String> {
    Ok(match markdown_vault::pairing::import(&payload) {
        Ok(value) => CommandResult::success(value),
        Err(error) => CommandResult::error(&error),
    })
}
