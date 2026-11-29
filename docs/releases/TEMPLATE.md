# 发布说明模板

复制为 `docs/releases/vX.Y.Z.md`，发布时自动使用。
Release 标题固定为 `Woo vX.Y.Z`，不需要额外的标题文件。

## 安装

| 平台 | 发布文件 | 说明 |
| --- | --- | --- |
| macOS · Apple Silicon | [Woo_macos-arm64.dmg](https://github.com/stophemo/Woo/releases/download/vX.Y.Z/Woo_macos-arm64.dmg) | 下载 DMG，拖入“应用程序” |
| Android · arm64-v8a | [Woo_android-arm64-v8a.apk](https://github.com/stophemo/Woo/releases/download/vX.Y.Z/Woo_android-arm64-v8a.apk) | 下载 APK，允许安装未知应用 |

### macOS 安装说明

如果已拖入“应用程序”目录，执行：

```bash
xattr -cr "/Applications/Woo.app"
open "/Applications/Woo.app"
```

也可以在 Finder 中右键应用图标，选择“打开”，或在“系统设置 → 隐私与安全性”中点击“仍要打开”。

## 更新内容

- 本次变更。
