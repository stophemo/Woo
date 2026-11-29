# 发布说明模板

> 复制为 `docs/releases/vX.Y.Z.md`，发布时自动使用。
> 标题可写在 `docs/releases/vX.Y.Z.title`（一行），不写则用「无我笔记 vX.Y.Z」。

## 安装

| 平台 | 文件 |
|---|---|
| macOS（Apple Silicon） | `Woo_macos-arm64.dmg` |
| Android（arm64-v8a） | `Woo_android-arm64-v8a.apk` |

> `latest.json` 是应用内自动更新元数据，不是安装包，普通用户无需下载。
> 本版 macOS 包若为 ad-hoc 签名，未完成 Apple 公证。

### macOS 安装说明

1. 下载 `Woo_macos-arm64.dmg`，双击打开。
2. 把 `Woo.app` 拖入「应用程序」文件夹。
3. 首次打开：在 Finder 中右键 `Woo.app` →「打开」；或进入「系统设置 → 隐私与安全性」→「仍要打开」。
4. 如果提示「已损坏」或「无法验证开发者」，在终端执行：

```bash
xattr -cr /Applications/Woo.app
open /Applications/Woo.app
```

不需要安装任何第三方根证书。

### Android 安装说明

1. 下载 `Woo_android-arm64-v8a.apk`。
2. 首次安装需允许「安装未知应用」。
3. 仅支持 arm64-v8a 设备。

## 更新内容

### 新功能

- 用一句话说明用户能感知的新能力。

### 改进

- 用一句话说明体验或稳定性改进。

### 技术细节

- 只写对排查问题有帮助的实现细节，不堆砌 commit。

### 已知限制

- 明确写出本版还没有解决的问题，避免用户误期待。

## 完整变更

📦 [vX.Y.Z-1...vX.Y.Z](https://github.com/stophemo/Woo/compare/vX.Y.Z-1...vX.Y.Z)
