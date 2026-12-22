# 发布版本与支持平台

Aura 目前**只发布两个桌面平台**：

| 平台 | 架构 | 发布文件 |
| --- | --- | --- |
| Windows 10/11 | x64（`x86_64-pc-windows-gnu`） | `aura-<version>-windows-x64.zip`、`checksums-windows-x64.txt` |
| macOS 11+ | Apple Silicon / arm64（`aarch64-apple-darwin`） | `aura-<version>-macos-arm64.dmg`、`aura-<version>-macos-arm64.zip`、`checksums-macos-arm64.txt` |

**暂不提供**：Linux、Windows ARM64、Intel（x86_64）macOS，以及 Windows MSI 安装包。其他平台可从源码构建（见 [README](../README.md) 的快速开始）。

最新发布页：<https://github.com/aura-browser/aura/releases/latest>

当前版本 `v0.1.0` 资产：

- <https://github.com/aura-browser/aura/releases/download/v0.1.0/aura-0.1.0-windows-x64.zip>
- <https://github.com/aura-browser/aura/releases/download/v0.1.0/aura-0.1.0-macos-arm64.dmg>
- <https://github.com/aura-browser/aura/releases/download/v0.1.0/aura-0.1.0-macos-arm64.zip>
- <https://github.com/aura-browser/aura/releases/download/v0.1.0/checksums-windows-x64.txt>
- <https://github.com/aura-browser/aura/releases/download/v0.1.0/checksums-macos-arm64.txt>

## 1. Windows x64

1. 下载 `aura-0.1.0-windows-x64.zip` 并解压。
2. 进入解压出的 `Aura-0.1.0-windows-x64` 文件夹，运行 `aura.exe`（绿色便携版，无安装器）。
3. 用户数据默认保存在 `%APPDATA%\aura`；使用 `--private` 完全不落盘，`--data-dir DIR` 可指定配置目录。

> **未签名提示**：当前没有配置 Windows Authenticode 代码签名证书，首次运行可能出现 SmartScreen 提示。请先用 `Get-FileHash -Algorithm SHA256 .\aura-0.1.0-windows-x64.zip` 校验哈希，确认与发布校验文件一致后选择「更多信息 → 仍要运行」。

压缩包内附带 `aura.exe`、`LICENSE`、`README.txt` 及可能的 MinGW 运行库（`libgcc_s_seh-1.dll`、`libwinpthread-1.dll`、`libstdc++-6.dll`，仅在需要时存在）。

## 2. macOS Apple Silicon（arm64）

1. 下载 `aura-0.1.0-macos-arm64.dmg` 并打开，把 **Aura** 拖入 Applications；或解压 `.zip` 后移动 `Aura.app`。
2. 需要 Apple Silicon Mac 与 macOS 11 或更高版本（**不支持 Intel Mac**）。
3. 首次打开请**右键点击 Aura → 打开**；若仍提示已损坏/无法验证，可在终端执行：

   ```bash
   xattr -dr com.apple.quarantine /Applications/Aura.app
   ```

> **ad-hoc 签名说明**：CI 在 macOS runner 上执行 `codesign --force --deep --sign -`（ad-hoc 签名）以适配 Apple Silicon，但**没有 Developer ID 证书，也未公证（notarization）**。因此 Gatekeeper 不会自动放行；应用图标、`Info.plist` 与可执行文件均已包含在签名的 App Bundle 内。待配置 Apple Developer 凭据后可在 workflow 中替换为正式签名与公证。

## 3. 校验

每个平台都会在 Release 中附带 SHA-256 校验文件：

```powershell
# Windows PowerShell
Get-FileHash -Algorithm SHA256 .\aura-0.1.0-windows-x64.zip
Get-Content .\checksums-windows-x64.txt
```

```bash
# macOS
shasum -a 256 aura-0.1.0-macos-arm64.dmg
cat checksums-macos-arm64.txt
```

## 4. 构建流水线

发布由 [`.github/workflows/release.yml`](../.github/workflows/release.yml) 在 GitHub 托管 runner 上**原生构建**：

| Job | Runner | 关键步骤 |
| --- | --- | --- |
| `build-windows-x64` | `windows-latest` (x64) | 安装 Go 1.27、MSYS2 MinGW64 GCC；Go 构建 `repos/TypeLua/cmd/aura-tlua-bridge` 为 Windows `libtlua.a`；`cargo build --release --locked -p aura-ui --target x86_64-pc-windows-gnu`；`scripts/package-windows.ps1` 打包 zip/校验；运行解压后的 `aura.exe --version` 冒烟测试 |
| `build-macos-arm64` | `macos-15` (Apple Silicon arm64) | 校验 `uname -m = arm64`；Go 原生构建 arm64 `libtlua.a`；`cargo build --release --locked -p aura-ui --target aarch64-apple-darwin`；`scripts/package-macos.sh` 生成 `Aura.app`、ad-hoc 签名、zip、dmg 与校验；`codesign --verify` 并运行 app 内二进制 `--version` |
| `publish` | `ubuntu-latest` | 下载两个平台的 artifacts，创建/更新 GitHub Release，写入平台说明与 SHA-256 校验 |

触发方式：

```bash
# 方式 A：推送版本 tag
git tag v0.1.0
git push origin v0.1.0

# 方式 B：手动运行（release 不存在时会在当前提交上创建 tag）
gh workflow run release.yml -f tag=v0.1.0
```

发布前检查（本地 Linux 开发机）：

```bash
cargo test --workspace
cargo build --release -p aura-ui --target <local-target>
```

应用图标 `assets/icon.png` 由 `python3 scripts/make_icon.py`（Pillow）生成；macOS 打包脚本会用 `sips` 与 `iconutil` 转换为 `AppIcon.icns`。

## 5. 供应链与安全

- 发布构建从打了 tag 的提交（或 `workflow_dispatch` 指定的当前提交）检出，并**递归检出 submodules**（`repos/aui`、`repos/logic`、`repos/browser`、`repos/TypeLua`），每个子模块固定在具体 commit。
- `Cargo.lock` 锁定 Rust 依赖；Go 桥通过 `repos/TypeLua/go.mod` 安装对应 Go 版本并构建 TypeLua 编译器。
- 当前未配置长期签名密钥或 Apple 公证凭据；Windows 二进制未签名、macOS 为 ad-hoc 签名。请务必核对 GitHub Release 中的 SHA-256 校验值并只从本仓库 Release 下载。
- 测试覆盖仍以 Linux 开发机为主（131 个测试）；发布冒烟测试在原生 Windows x64 与 macOS arm64 runner 上验证 `--version`、PE/Mach-O 架构与签名完整性。尚未在 CI 中运行完整 UI 自动化或原生桌面测试。
