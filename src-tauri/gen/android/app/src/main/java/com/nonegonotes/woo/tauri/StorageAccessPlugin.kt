package com.nonegonotes.woo.tauri

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.Settings
import androidx.activity.result.ActivityResult
import androidx.core.content.ContextCompat
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

/**
 * 设备存储模式的最小原生桥。
 *
 * Android 11+ 使用 MANAGE_EXTERNAL_STORAGE（“所有文件访问”），
 * Android 10 及以下检查旧的 WRITE_EXTERNAL_STORAGE 权限。
 * 不在这里做 SAF 目录树；Woo 的 vault 是共享存储中的真实路径。
 */
@InvokeArg
class PickFolderArgs {
  var currentPath: String? = null
}

@TauriPlugin
class StorageAccessPlugin(private val activity: Activity) : Plugin(activity) {
  @Command
  fun status(invoke: Invoke) {
    resolveStatus(invoke)
  }

  @Command
  fun request(invoke: Invoke) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      if (Environment.isExternalStorageManager()) {
        resolveStatus(invoke)
        return
      }
      val packageUri = Uri.parse("package:${activity.packageName}")
      val appIntent = Intent(
        Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
        packageUri
      )
      try {
        startActivityForResult(invoke, appIntent, "permissionResult")
      } catch (_: Exception) {
        // 某些 ROM 没有应用级入口，退回全局“所有文件访问”页面。
        val allFilesIntent = Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION)
        startActivityForResult(invoke, allFilesIntent, "permissionResult")
      }
      return
    }

    if (legacyGranted()) {
      resolveStatus(invoke)
      return
    }
    val settingsIntent = Intent(
      Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
      Uri.parse("package:${activity.packageName}")
    )
    startActivityForResult(invoke, settingsIntent, "permissionResult")
  }

  @ActivityCallback
  fun permissionResult(invoke: Invoke, _result: ActivityResult) {
    resolveStatus(invoke)
  }

  @Command
  fun pickFolder(invoke: Invoke) {
    val args = invoke.parseArgs(PickFolderArgs::class.java)
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
      addFlags(Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
    }

    // 从当前 vault 打开时，直接把选择器定位到它，避免用户每次从根目录翻。
    val current = args.currentPath
    if (!current.isNullOrBlank()) {
      val root = Environment.getExternalStorageDirectory().absolutePath
      if (current.startsWith(root)) {
        val relative = current.removePrefix(root).trim('/')
        val documentId = if (relative.isEmpty()) "primary:" else "primary:$relative"
        val initialUri = DocumentsContract.buildTreeDocumentUri(
          "com.android.externalstorage.documents",
          documentId
        )
        intent.putExtra("android.provider.extra.INITIAL_URI", initialUri)
      }
    }

    startActivityForResult(invoke, intent, "folderResult")
  }

  @ActivityCallback
  fun folderResult(invoke: Invoke, result: ActivityResult) {
    try {
      if (result.resultCode != Activity.RESULT_OK) {
        invoke.reject("已取消选择")
        return
      }
      val uri = result.data?.data ?: run {
        invoke.reject("没有拿到文件夹")
        return
      }
      val documentId = DocumentsContract.getTreeDocumentId(uri)
      val parts = documentId.split(":", limit = 2)
      if (parts.size != 2 || parts[0] != "primary") {
        invoke.reject("目前只支持设备主存储中的文件夹")
        return
      }
      val path = Environment.getExternalStorageDirectory().absolutePath +
        "/" + parts[1].trimStart('/')
      val response = JSObject()
      response.put("path", path)
      invoke.resolve(response)
    } catch (error: Exception) {
      invoke.reject(error.message ?: "无法解析文件夹路径")
    }
  }

  private fun resolveStatus(invoke: Invoke) {
    val result = JSObject()
    result.put("granted", granted())
    result.put("sdk", Build.VERSION.SDK_INT)
    invoke.resolve(result)
  }

  private fun granted(): Boolean {
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      Environment.isExternalStorageManager()
    } else {
      legacyGranted()
    }
  }

  private fun legacyGranted(): Boolean {
    return ContextCompat.checkSelfPermission(
      activity,
      Manifest.permission.WRITE_EXTERNAL_STORAGE
    ) == PackageManager.PERMISSION_GRANTED
  }
}
