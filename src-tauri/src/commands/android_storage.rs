//! Android 设备存储权限桥。
//!
//! 设备存储模式使用 `MANAGE_EXTERNAL_STORAGE`（与 Obsidian 一致），
//! 让 Rust 后端继续用普通路径读写共享目录；应用存储模式不需要权限。

use crate::commands::CommandResult;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageStatus {
    pub granted: bool,
    pub sdk: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedFolder {
    pub path: String,
}

#[tauri::command(rename_all = "camelCase", rename = "androidStorageStatus")]
pub async fn android_storage_status(
    app: AppHandle,
) -> Result<CommandResult<StorageStatus>, String> {
    #[cfg(target_os = "android")]
    {
        return Ok(match android::status(&app).await {
            Ok(status) => CommandResult::success(status),
            Err(error) => CommandResult::error(&error),
        });
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(CommandResult::success(StorageStatus {
            granted: true,
            sdk: 0,
        }))
    }
}

#[tauri::command(rename_all = "camelCase", rename = "androidStorageRequest")]
pub async fn android_storage_request(
    app: AppHandle,
) -> Result<CommandResult<StorageStatus>, String> {
    #[cfg(target_os = "android")]
    {
        return Ok(match android::request(&app).await {
            Ok(status) => CommandResult::success(status),
            Err(error) => CommandResult::error(&error),
        });
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(CommandResult::success(StorageStatus {
            granted: true,
            sdk: 0,
        }))
    }
}

#[tauri::command(rename_all = "camelCase", rename = "androidStoragePickFolder")]
pub async fn android_storage_pick_folder(
    app: AppHandle,
    current_path: Option<String>,
) -> Result<CommandResult<PickedFolder>, String> {
    #[cfg(target_os = "android")]
    {
        return Ok(match android::pick_folder(&app, current_path).await {
            Ok(path) => CommandResult::success(PickedFolder { path }),
            Err(error) => CommandResult::error(&error),
        });
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, current_path);
        Ok(CommandResult::error("当前平台不支持 Android 文件夹选择"))
    }
}

#[cfg(target_os = "android")]
pub(crate) mod android {
    use super::StorageStatus;
    use serde::{Deserialize, Serialize};
    use tauri::{
        plugin::{Builder, PluginHandle, TauriPlugin},
        AppHandle, Manager, Runtime,
    };

    const PLUGIN_IDENTIFIER: &str = "com.nonegonotes.woo.tauri";

    #[derive(Debug)]
    struct AndroidStorage<R: Runtime>(PluginHandle<R>);

    #[derive(Serialize)]
    struct EmptyArgs {}

    pub(crate) fn init<R: Runtime>() -> TauriPlugin<R> {
        Builder::<R>::new("storage-access")
            .setup(|app, api| {
                let handle =
                    api.register_android_plugin(PLUGIN_IDENTIFIER, "StorageAccessPlugin")?;
                app.manage(AndroidStorage(handle));
                Ok(())
            })
            .build()
    }

    pub(super) async fn status<R: Runtime>(app: &AppHandle<R>) -> Result<StorageStatus, String> {
        let handle = app.state::<AndroidStorage<R>>().0.clone();
        handle
            .run_mobile_plugin_async("status", EmptyArgs {})
            .await
            .map_err(|error| error.to_string())
    }

    pub(super) async fn request<R: Runtime>(app: &AppHandle<R>) -> Result<StorageStatus, String> {
        let handle = app.state::<AndroidStorage<R>>().0.clone();
        handle
            .run_mobile_plugin_async("request", EmptyArgs {})
            .await
            .map_err(|error| error.to_string())
    }

    pub(super) async fn pick_folder<R: Runtime>(
        app: &AppHandle<R>,
        current_path: Option<String>,
    ) -> Result<String, String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Picked {
            path: String,
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct PickFolderArgs {
            current_path: Option<String>,
        }

        let handle = app.state::<AndroidStorage<R>>().0.clone();
        let picked: Picked = handle
            .run_mobile_plugin_async("pickFolder", PickFolderArgs { current_path })
            .await
            .map_err(|error| error.to_string())?;
        Ok(picked.path)
    }
}
