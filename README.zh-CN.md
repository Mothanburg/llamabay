# LlamaBay

[![CI](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml/badge.svg)](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Mothanburg/llamabay)](https://github.com/Mothanburg/llamabay/releases/latest)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

[English](README.md) | **简体中文**

一个基于 Rust 与 [`gpui-kit`](https://github.com/longbridge/gpui-kit) 构建的轻量、跨平台 [`llama.cpp`](https://github.com/ggml-org/llama.cpp) 服务端图形化启动器，支持 `llama serve`、`llama-server` 及兼容标准 `--help` 输出的衍生版本。

应用以单个原生可执行文件分发，无需 Python、Node.js、Electron 或 WebView。LlamaBay 不捆绑 `llama.cpp`，也不重复造聊天界面，而是专注于把「配置参数 → 启动前校验 → 进程启停与探活 → 实时日志 → 接入客户端」做到直观、可靠。

![本地运行 Qwen3 Embedding，显示 GGUF 元数据和实时日志](docs/screenshots/running.png)

| 深色模式下搜索参数 | API 地址与脱敏命令 |
| --- | --- |
| ![按缓存类型筛选](docs/screenshots/search.png) | ![测试需要认证的接口](docs/screenshots/api.png) |

---

## 下载最新版本

打开 [最新正式版](https://github.com/Mothanburg/llamabay/releases/latest)，按系统和处理器选择文件名以对应后缀结尾的压缩包。实际可用的构建以该版本的下载列表为准。

| 平台 | 处理器 | 最低兼容目标 | 文件名后缀 |
| --- | --- | --- | --- |
| Windows x64 | Intel / AMD | Windows 10 | `x86_64-pc-windows-msvc.zip` |
| Windows ARM64 | Snapdragon / ARM64 | Windows 11 | `aarch64-pc-windows-msvc.zip` |
| Linux x64 | Intel / AMD | glibc 2.31 | `x86_64-unknown-linux-gnu.tar.gz` |
| Linux AArch64 | ARM64 | glibc 2.31 | `aarch64-unknown-linux-gnu.tar.gz` |
| macOS Apple Silicon | Apple Silicon | macOS 13 | `aarch64-apple-darwin.tar.gz` |
| macOS Intel | Intel Mac | macOS 13 | `x86_64-apple-darwin.tar.gz` |

Linux 用户可用 `getconf GNU_LIBC_VERSION` 查看 glibc 版本。开窗需要 X11 或 Wayland 和可用的 Vulkan 驱动。详见[平台要求](docs/PLATFORMS.md)。

下载同一版本的 `SHA256SUMS.txt`，按发布页的命令计算压缩包的 SHA-256，逐字比对同名文件的校验值。若不一致，请丢弃文件。校验和仅用于检查文件完整性。应用未经发布者签名或 macOS 公证，链接器可能生成临时签名。

Windows SmartScreen 或 macOS Gatekeeper 可能提示发布者未知。请先核实下载来源和校验和。若仍有疑问，请从源码构建，保留系统安全设置。

解压后，在 Windows 上运行 `llamabay.exe`，在 macOS 上将 `LlamaBay.app` 移到「应用程序」。Linux 下可直接运行 `./llamabay`，也可以在解压目录中执行以下命令安装程序、桌面入口和图标。请确保桌面会话的 `PATH` 包含 `$HOME/.local/bin`。

```bash
install -Dm755 llamabay "$HOME/.local/bin/llamabay"
install -Dm644 llamabay.desktop "$HOME/.local/share/applications/llamabay.desktop"
install -Dm644 llamabay.svg "$HOME/.local/share/icons/hicolor/scalable/apps/llamabay.svg"
```

---

## 快速启动

1. 从 [llama.cpp 发布页](https://github.com/ggml-org/llama.cpp/releases) 下载适配操作系统和 CPU 架构的安装包。不确定时先用 CPU 版本，使用 GPU 时请选择匹配显卡和驱动的版本。完整解压以保留动态库。
2. 打开 LlamaBay。统一入口 `llama` 需要服务子命令，独立程序 `llama-server` 可直接启动。建议保留自动模式。若桌面会话与终端的 `PATH` 不同，请浏览或粘贴程序绝对路径，再重新探测。Linux 文件选择器需要可用的桌面 Portal 及其后端。
3. 拖入本地 GGUF 文件，或在「高级参数」配置远程来源。视觉模型如需投影文件，请关联匹配的 `mmproj`。默认监听 `127.0.0.1:9931`。开放给其他设备前，请先设置 API Key。
4. 点击「启动服务」（`F5`）。状态变绿后，可打开 WebUI，或从「校验与 API」面板复制地址与测试命令。启用认证时，先在终端设置 `LLAMA_API_KEY` 环境变量。命令预览显示下次启动配置，运行中的地址、别名及认证配置保持不变。
5. 按 `Shift+F5` 停止服务。关闭应用也会停止受管进程。若统一入口列出 `serve-child` 且帮助信息通过校验，自动模式会优先使用它。手动选择 `serve` 或 `server` 时，[共享后台路由服务](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md#service-mode-run-as-daemon) 可能继续运行。LlamaBay 不会主动终止独立运行的服务。

### 预设与常见问题

通过「更多 → 保存预设」导出 JSON。用「更多 → 加载预设」或 `llamabay --preset "my model.json"` 加载。确认切换前请核对陌生程序的路径。加载后需重新填写密钥。相对模型路径以启动器工作目录为基准。

| 现象 | 排查建议 |
| --- | --- |
| Linux 下没有出现窗口 | 在终端运行 `./llamabay`。若出现 `No GPU adapter`，请检查桌面会话和 Vulkan 驱动。仅满足 glibc 版本要求仍可能无法渲染。 |
| 端口被占用 | 在 1–65535 中选择空闲端口，检查是否已有服务或共享路由占用端口。 |
| 模型加载失败 | 查看实时日志末尾的错误，检查 GGUF 是否完整、路径和投影文件是否正确、服务版本是否支持该模型。 |
| 显存不足 | 减少 GPU 卸载层数、上下文长度或并发请求数，尝试更小的量化模型。 |
| 健康检查异常 | HTTP 503 表示仍在加载。401/403 时检查前缀和密钥。重试使用运行中的配置，修改后需重启。探活仅向回环地址发送密钥。 |
| 服务已就绪，但 WebUI 返回 401 | LlamaBay 打开网址时不会附带密钥。设置 API 前缀后，部分版本也会要求 WebUI 页面通过认证。请使用支持认证的 API 客户端，或配置浏览器仅向该服务器发送 Bearer 令牌。请勿将密钥写入网址。 |
| 日志为空 | 清除过滤条件并查看匹配行数。 |

各版本的桌面与推理实测范围见[发布说明](https://github.com/Mothanburg/llamabay/releases/latest)。欢迎通过[兼容性表单](https://github.com/Mothanburg/llamabay/issues/new?template=compatibility.yml)反馈系统、服务端版本和推理后端。

---

## 核心功能

- **基于本地 `--help` 动态生成参数界面**
  - 启动时直接解析当前 `llama.cpp` 二进制的 `--help` 输出，降低上游参数频繁变动带来的维护成本。
  - 为 ~160 个中高频常用参数提供中英双语可读标题，冷门或分支特有参数自动展示 `--flag` 与 `--help` 简明摘要；当旧预设中包含新版本已移除的参数时，提供 **Upgrade Flag Diff** 提示并支持一键移至额外参数或清理。
- **轻量 GGUF 文件头解析与 `mmproj` 匹配**
  - 异步读取 GGUF v2/v3 元数据（跳过大词表数组），展示模型架构、量化格式、层数、上下文长度、MoE 专家数与体积。
  - 优先按文件名筛选同目录 `*mmproj*.gguf` 视觉投影，必要时在后台轻量校验文件头。
- **后台探测、校验与异步进程管理 (`LaunchPlan`)**
  - 二进制探测（10 秒超时且可取消）、设备查询（`--list-devices`）、GGUF 解析、路径/端口防抖校验、自动保存及服务停止均在后台执行，不阻塞界面交互。
  - 每次启动生成不可变 `LaunchPlan`，用于启动前校验、进程创建和探活。运行时修改配置只影响下次启动。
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
  无需 Python、Node.js、GTK、Qt 或 WebView，仅动态链接桌面环境常见的系统图形库（`libxcb`、`libxkbcommon`、`libxkbcommon-x11`、`libwayland-client`、`libvulkan`、`libfontconfig`、`libfreetype`）。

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

<a id="build"></a>

- Rust `1.100+`（`edition = "2024"`）
- **Ubuntu 24.04 / Debian Linux：**

```bash
sudo apt update && sudo apt install -y \
  build-essential clang cmake pkg-config \
  libfontconfig-dev libfreetype-dev \
  libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libx11-xcb-dev \
  libvulkan-dev libvulkan1 mesa-vulkan-drivers \
  libssl-dev libzstd-dev
```

- **macOS：** 安装 Xcode 命令行工具，在 Intel Mac 或 Apple Silicon 原生终端中执行 `export MACOSX_DEPLOYMENT_TARGET=13.0`。
- **Windows：** 安装对应架构的 Rust MSVC、Visual Studio C++ 桌面开发工具及 Windows SDK（`rc.exe`、`fxc.exe`）。ARM64 还需要 LLVM `clang-cl`。

### 编译与测试

```bash
# 运行核心领域层测试（纯 Rust，无需图形环境）
cargo test -p llamabay-core --locked

# 运行 GUI 无头集成测试
cargo test -p llamabay --features test-support --locked

# 编译 Release 可执行文件
cargo build --release --locked -p llamabay
./target/release/llamabay
```

欢迎提交 Issue 与 PR，请遵守[社区规范](CODE_OF_CONDUCT.md)，详见 [CONTRIBUTING.md](CONTRIBUTING.md) 与 [SECURITY.md](SECURITY.md)。

---

## 路线图

历史更新见[变更日志](CHANGELOG.md)。

- 原生 Router Mode（`--models-preset models.ini`）保留注释的双向可视化编辑器
- 交互式多 GPU 设备选择与 `--tensor-split` 比例辅助
- 可选最小化到系统托盘后台驻留

---

## 开源许可

本项目采用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双许可协议，可任选其一使用。
第三方依赖与图标许可声明见 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)。
