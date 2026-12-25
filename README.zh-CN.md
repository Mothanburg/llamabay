# LlamaBay

[![CI](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml/badge.svg)](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

[English](README.md) | **简体中文**

一个基于 Rust 与 [`gpui-kit`](https://github.com/longbridge/gpui-kit) 构建的**单文件、零运行时依赖、跨平台 [`llama.cpp`](https://github.com/ggml-org/llama.cpp) 图形化启动器**，原生适配 `llama serve`、`llama-server` 及 `ik_llama.cpp` 等各类 fork。

**无 Electron、无 Python/Qt、无 WebView、不硬编码易过期的参数表、不重复造聊天套壳。**

---

## 为什么做 LlamaBay？

`llama.cpp` 每天发布多个版本，硬编码参数表的启动器很快就会腐烂；而官方零配置 App 又隐藏了高级调参且不支持 Linux。LlamaBay 专注于把「配参 → 校验 → 启停 → 探活 → 看日志 → 接入客户端」做到极致干净、快、永不过期。

| 工具 | 运行时 / 分发形态 | 支持平台 | 参数覆盖与维护性 | 是否臃肿 |
| :--- | :--- | :--- | :--- | :--- |
| **LlamaBay** | **Rust + GPUI 真单文件** | **Windows · macOS · Linux** | **运行时 `--help` 100% 自省 + 高频精选层 + Upgrade Flag Diff** | 极度克制（直接打开原生 WebUI / 复制 API 地址） |
| 官方 `Llama` App | Swift / WinUI 3 | 仅 macOS 15+ (Apple Silicon) · Win11 | 极简黑盒，不暴露高级参数 | 带模型推荐与桌面浮层 |
| LM Studio / Jan | Electron / 重型套件 | Win · macOS · Linux | 覆盖有限，滞后上游每日构建 | 全家桶体积大 |
| `llama-swap` | Go 单文件 (YAML) | Win · macOS · Linux | 手写 YAML，无参数表单 | 专注多模型热切换代理 |
| Python / .NET GUI | Python / PySide / .NET | 多偏向 Windows | 硬编码参数表 | 常捆绑聊天/下载器/压测 |

---

## 核心特性

- **运行时 `--help` 自省引擎（永不腐烂）**
  - 自动探测 `llama`（`serve` / `server`）、独立 `llama-server` 或任意自定义 fork。
  - 启动时自动解析 `--help`，完整提取 4 大分组、跨行 `allowed values`、正反三态开关（如 `--kv-offload` / `--no-kv-offload`）、默认值与 `LLAMA_ARG_*` 环境变量。
  - 对 ~40 个高频核心参数叠加精选体验（频率排序分组、滑块、文件选择、联动显隐、敏感脱敏），其余 200+ 参数自动收纳且支持全局搜索自动展开。
  - **升级参数差异提示（Upgrade Flag Diff）**：升级 `llama.cpp` 后加载旧配置/预设时，自动标出不再受支持的参数，支持一键「移至额外参数」或「清理」。
- **零依赖 GGUF 文件头快读 & `mmproj` 自动配对**
  - 毫秒级跳过大词表数组直读 GGUF v2/v3 元数据，展示模型架构、量化类型、层数、上下文长度、MoE 专家数与文件体积。
  - 自动扫描同目录 `*mmproj*.gguf` 视觉投影文件，支持一键关联。
- **严密跨平台进程托管**
  - **Windows**：`CREATE_NO_WINDOW` + Win32 Job Object（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）。
  - **Linux / macOS**：独立进程组（`setsid` + `killpg`）+ Linux `PR_SET_PDEATHSIG`，杜绝崩溃或退出后留下僵尸 `llama-server` 霸占显存。
  - 去 ANSI 实时日志、`/health` 探活、Bash / PowerShell 命令预览、一键复制 OpenAI (`/v1`) / Anthropic Messages 端点与 `curl` 测试命令。
- **默认安全 & 双语 Locale**
  - `--api-key`、`--hf-token`、`--connect-code` 等敏感字段**绝不落盘**到自动缓存或导出预设。
  - 内置 **English** / **简体中文** 热切换（`rust-i18n` 编译期打包进单二进制，运行期零外部文件）。

---

## 从源码构建

### 环境要求

- Rust `1.100+`（`edition = "2024"`）
- **Ubuntu 24.04 / Debian Linux** 最小图形依赖（无需 GTK3 或 WebKit）：

```bash
sudo apt update && sudo apt install -y \
  build-essential clang pkg-config \
  libfontconfig-dev libfreetype-dev \
  libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libx11-xcb-dev \
  libvulkan-dev libvulkan1 mesa-vulkan-drivers \
  libssl-dev libzstd-dev
```

- **macOS**：Xcode Command Line Tools（原生 Metal / CoreText）。
- **Windows**：Visual Studio Build Tools（MSVC + DirectX）。

### 编译与测试

```bash
# 运行核心领域层测试（纯 Rust，无图形依赖）
cargo test -p llamabay-core

# 运行 GUI 无头集成测试
cargo test -p llamabay --features test-support

# 编译 Release 单文件
cargo build --release -p llamabay
./target/release/llamabay
```

### 快捷键

- `F5`：启动服务
- `Shift+F5`：停止服务
- `Ctrl+F` / `Cmd+F`：聚焦参数搜索框
- `Ctrl+L` / `Cmd+L`：清空日志
- `Ctrl+Shift+C` / `Cmd+Shift+C`：复制启动命令

---

## 后续路线（Phase 2 — v0.2）

- 原生 Router Mode（`--models-preset models.ini`）双向可视化编辑器（直接读写标准 INI，零锁定）
- 交互式多 GPU 设备选择与 `--tensor-split` 辅助
- 可选最小化到系统托盘后台驻留
- GitHub Actions 三端（Windows / macOS / Linux）自动打包 Release 与 `SHA256SUMS`

---

## 开源许可

本项目采用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双许可协议。
