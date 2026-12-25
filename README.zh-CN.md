# LlamaBay

[![CI](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml/badge.svg)](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Mothanburg/llamabay?include_prereleases)](https://github.com/Mothanburg/llamabay/releases)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

[English](README.md) | **简体中文**

一个基于 Rust 与 [`gpui-kit`](https://github.com/longbridge/gpui-kit) 构建的轻量、跨平台 [`llama.cpp`](https://github.com/ggml-org/llama.cpp) 服务端图形化启动器，支持 `llama serve`、`llama-server` 及兼容标准 `--help` 输出的衍生版本。

应用以单个原生可执行文件分发，无需 Python、Node.js、Electron 或 WebView。LlamaBay 不捆绑 `llama.cpp`，也不重复造聊天界面，而是专注于把「配置参数 → 启动前校验 → 进程启停与探活 → 实时日志 → 接入客户端」做到直观、可靠。

---

## 下载最新版本

预编译产物发布在 [GitHub Releases](https://github.com/Mothanburg/llamabay/releases)：

| 平台 | 发布包 | 包含内容 |
| :--- | :--- | :--- |
| Windows x64 | `llamabay-<version>-x86_64-pc-windows-msvc.zip` | `llamabay.exe`、许可证与说明文档 |
| macOS (Apple Silicon) | `llamabay-<version>-aarch64-apple-darwin.tar.gz` | `LlamaBay.app`、许可证与说明文档 |
| Linux x64 | `llamabay-<version>-x86_64-unknown-linux-gnu.tar.gz` | `llamabay`、`llamabay.desktop`、许可证与说明文档 |
| 校验和 | `SHA256SUMS.txt` | 全部发布包的 SHA-256 校验值 |

> **签名与公证说明（v0.1.0）：** 首个公开版本**暂未进行代码签名与公证**。
> - **macOS：** 解压 `LlamaBay.app` 后，如遇 Gatekeeper 拦截，可在终端执行 `xattr -dr com.apple.quarantine LlamaBay.app`（或右键点击 →「打开」）。
> - **Windows：** 如遇 SmartScreen 未知发布者提示，核对 `SHA256SUMS.txt` 无误后点击「更多信息 → 仍要运行」。

---

## 三步快速启动

1. **准备 `llama.cpp`：** 确保本地已安装 `llama`（统一入口）或 `llama-server`（在 `PATH` 中，或记住其路径）。
2. **打开 LlamaBay 并选择模型：** LlamaBay 会自动探测本地可执行文件并解析 `--help` 构建界面。选择本地 `.gguf` 模型（如同目录存在 `*mmproj*.gguf` 视觉投影文件，会提示一键关联），按需微调上下文长度、GPU 层数或端口等常用配置。
3. **启动并接入：** 点击**启动**（或按 `F5`）。等待 `/health` 就绪后，可直接**打开 WebUI**，或在底部面板复制 OpenAI (`/v1`)、Anthropic Messages 地址与 `curl` 测试命令。

---

## 支持平台与已测试的 `llama.cpp` 版本

| 平台 | 支持情况 | 说明 |
| :--- | :--- | :--- |
| Windows 10/11 (x64) | 提供预编译包 & 源码构建 | 原生 DirectX 渲染；通过 Win32 Job Object 管理子进程清理 |
| macOS 13+ (Apple Silicon) | 提供预编译 `.app` & 源码构建 | 原生 Metal / CoreText 渲染；Intel Mac 可通过源码编译使用 |
| Linux (x64) | 提供预编译包 & 源码构建 | 支持 Wayland / X11 + Vulkan（或 Mesa）；依赖常见桌面图形系统库（`libxcb`、`libxkbcommon`、`libvulkan`、`libfontconfig`） |

**已验证兼容的 `llama.cpp` 形态：**
- 统一入口 `llama serve`（已基于 `b13499` 完整验证）
- 独立可执行文件 `llama-server`（兼容 `--mmap`、`--mlock`、`--model-draft` 等旧参数）
- 遵循标准 `--help` 文本格式的衍生分支（如 `ik_llama.cpp`）

---

## 核心功能

- **基于本地 `--help` 动态生成参数界面**
  - 启动时直接解析当前 `llama.cpp` 二进制的 `--help` 输出，降低上游参数频繁变动带来的维护成本。
  - 为 ~160 个中高频常用参数提供中英双语可读标题，冷门或分支特有参数自动展示 `--flag` 与 `--help` 简明摘要；当旧预设中包含新版本已移除的参数时，提供 **Upgrade Flag Diff** 提示并支持一键移至额外参数或清理。
- **轻量 GGUF 文件头解析与 `mmproj` 匹配**
  - 异步读取 GGUF v2/v3 元数据（跳过大词表数组），展示模型架构、量化格式、层数、上下文长度、MoE 专家数与体积。
  - 优先按文件名筛选同目录 `*mmproj*.gguf` 视觉投影，必要时在后台轻量校验文件头。
- **全异步无卡顿架构与不可变启动快照 (`LaunchPlan`)**
  - 二进制探测（10 秒超时且可取消）、设备查询（`--list-devices`）、GGUF 解析、路径/端口防抖校验、自动保存及服务停止均在后台执行，不阻塞界面交互。
  - 每次启动生成不可变 `LaunchPlan`，确保命令预览、启动前校验、实际执行参数与运行中的 API 地址严格一致；运行期间修改配置不会干扰当前运行地址。
- **跨平台进程托管与虚拟化实时日志**
  - 统一进程状态机（`未启动 → 启动中 → 加载模型 → 运行中 / 健康检查超时 → 停止中`），实时流式展示去 ANSI 日志，支持 5,000 行虚拟滚动回看与关键字过滤。
  - 退出时通过 Windows Job Object 或 Unix 进程组（`setsid` + `killpg`，Linux 辅以 `PR_SET_PDEATHSIG`）清理子进程。
- **默认脱敏保护与内置双语**
  - `--api-key`、`--hf-token`、`-hft`、`--connect-code` 等敏感参数不会落盘到 `state.json` 或导出预设（包括填写在「额外命令行参数」中的情况）；命令预览与默认复制均自动脱敏，同时提供明确的「复制完整命令」入口。
  - 导入指向陌生可执行文件的预设前会弹窗确认，避免未经确认即执行外部程序。
  - 内置 **English** / **简体中文** 热切换，文案编译期打包在可执行文件内。

---

## 配置目录与常见问题

默认情况下，LlamaBay 将自动保存的 `state.json`（及损坏备份）放在各系统标准配置目录中：

- **Linux：** `~/.config/llamabay/`（或 `$XDG_CONFIG_HOME/llamabay/`）
- **macOS：** `~/Library/Application Support/io.github.Mothanburg.llamabay/`
- **Windows：** `%APPDATA%\Mothanburg\llamabay\config\`

可通过 `--state-dir <DIR>` 参数或 `LLAMABAY_STATE_DIR` 环境变量自定义配置目录（适合便携模式或多实例隔离）。

### 常见问题

- **`state.json` 损坏了怎么办？**
  LlamaBay 不会静默覆盖损坏文件，而是自动将其重命名为 `state.json.corrupt.<时间戳>` 保留在同一目录下，并以默认配置启动同时弹出提示。
- **为什么不内置 `llama.cpp` 或聊天界面？**
  `llama.cpp` 迭代迅速且针对 CUDA / Vulkan / ROCm / Metal / SYCL 硬件后端差异极大，并且自身已内置完善的 WebUI。保持解耦可让你随时独立升级 `llama.cpp` 并配合任意 OpenAI / Anthropic 客户端使用。
- **Linux 运行还需要安装额外运行时吗？**
  无需 Python、Node.js、GTK、Qt 或 WebView，仅动态链接桌面环境常见的系统图形库（`libxcb`、`libxkbcommon`、`libwayland-client`、`libvulkan`、`libfontconfig`、`libfreetype`）。

---

## CLI 参数与快捷键

### CLI 参数

```text
llamabay [OPTIONS]
  --state-dir <DIR>     指定配置与缓存目录
  --preset <FILE>       启动时加载指定的 JSON 预设文件
  --locale <en|zh-CN>   指定界面语言
  -V, --version         打印版本号并退出
  -h, --help            打印帮助信息并退出
```

### 快捷键

- `F5`：启动服务
- `Shift+F5`：停止服务
- `Ctrl+F` / `Cmd+F`：聚焦参数搜索框（自动展开高级参数区）
- `Ctrl+L` / `Cmd+L`：清空日志
- `Ctrl+Shift+C` / `Cmd+Shift+C`：复制脱敏后的启动命令

---

## 从源码构建与参与贡献

### 环境要求

- Rust `1.100+`（`edition = "2024"`）
- **Ubuntu 24.04 / Debian Linux：**

```bash
sudo apt update && sudo apt install -y \
  build-essential clang pkg-config \
  libfontconfig-dev libfreetype-dev \
  libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libx11-xcb-dev \
  libvulkan-dev libvulkan1 mesa-vulkan-drivers \
  libssl-dev libzstd-dev
```

- **macOS：** 安装 Xcode Command Line Tools（`xcode-select --install`）。
- **Windows：** 安装 Visual Studio Build Tools（MSVC C++ 桌面开发工具集）。

### 编译与测试

```bash
# 运行核心领域层测试（纯 Rust，无需图形环境）
cargo test -p llamabay-core

# 运行 GUI 无头集成测试
cargo test -p llamabay --features test-support

# 编译 Release 可执行文件
cargo build --release -p llamabay
./target/release/llamabay
```

欢迎提交 Issue 与 PR，详见 [CONTRIBUTING.md](CONTRIBUTING.md) 与 [SECURITY.md](SECURITY.md)。

---

## 路线图（v0.2）

- 原生 Router Mode（`--models-preset models.ini`）保留注释的双向可视化编辑器
- 交互式多 GPU 设备选择与 `--tensor-split` 比例辅助
- 可选最小化到系统托盘后台驻留与自定义应用图标

---

## 开源许可

本项目采用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双许可协议，可任选其一使用。
第三方依赖与图标许可声明见 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)。
