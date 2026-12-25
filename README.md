# LlamaBay

[![CI](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml/badge.svg)](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

**English** | [简体中文](README.zh-CN.md)

A **single-binary, zero-runtime, cross-platform GUI launcher** for [`llama.cpp`](https://github.com/ggml-org/llama.cpp) (`llama serve`, `llama-server`, and forks like `ik_llama.cpp`), built in Rust with [`gpui-kit`](https://github.com/longbridge/gpui-kit).

**No Electron. No Python. No WebView. No hardcoded stale flag tables. No reinvented chat UI.**

---

## Why LlamaBay?

`llama.cpp` ships multiple builds per day. Hardcoded GUI launchers go stale within weeks, while official zero-config apps hide advanced parameters and omit Linux. LlamaBay focuses strictly on being a fast, native, future-proof control bay for power users and developers.

| Tool | Runtime / Delivery | Platforms | Flag Coverage | Chat / Proxy Bloat |
| :--- | :--- | :--- | :--- | :--- |
| **LlamaBay** | **Single native binary (Rust + GPUI)** | **Windows · macOS · Linux** | **100% live `--help` introspection + curated overlay + Upgrade Flag Diff** | None (opens native WebUI + copies API URLs) |
| Official `Llama` App | Swift / WinUI 3 | macOS 15+ (Apple Silicon) · Win11 | Minimal / hidden | Built-in catalog & overlay |
| LM Studio / Jan | Electron / heavy bundle | Win · macOS · Linux | Partial, lags nightly builds | Full all-in-one suite |
| `llama-swap` | Single Go binary (YAML) | Win · macOS · Linux | Manual YAML only | Multi-model hot-swap proxy |
| Python / .NET GUIs | Python / PySide / .NET runtime | Often Windows-first | Hardcoded flag lists | Often bundles chat / bench / downloaders |

---

## Key Features

- **Self-Introspecting `--help` Engine (Never Goes Stale)**
  - Automatically detects unified `llama` (`serve` / `server`), standalone `llama-server`, or custom forks (`ik_llama`).
  - Parses `--help` at runtime to discover every flag, multi-line `allowed values`, negatable tristate switches (`--kv-offload` / `--no-kv-offload`), defaults, and `LLAMA_ARG_*` env vars.
  - Layers a curated overlay on top of the ~40 most-used flags (frequency-ordered groups, sliders, file pickers, dependency visibility, secret protection) while surfacing all 200+ remaining flags automatically.
  - **Upgrade Flag Diff**: warns you when a saved state or preset contains flags removed in a newer `llama.cpp` build, with one-click *Move to Extra Args* or *Remove*.
- **Zero-Dependency GGUF Header Reader & `mmproj` Auto-Pairing**
  - Reads GGUF v2/v3 metadata headers in milliseconds (stream-skipping large tokenizer arrays) to display architecture, quantization, layer count, context length, MoE experts, and file size.
  - Automatically detects sibling `*mmproj*.gguf` vision projectors and offers one-click pairing.
- **Clean Cross-Platform Process Supervision**
  - **Windows**: `CREATE_NO_WINDOW` + Win32 Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`).
  - **Linux / macOS**: dedicated process group (`setsid` + `killpg`) + Linux `PR_SET_PDEATHSIG` — never leaves orphaned `llama-server` processes holding VRAM.
  - Live ANSI-stripped log drawer, `/health` polling, Bash & PowerShell command preview, and ready-to-copy OpenAI (`/v1`), Anthropic Messages, and `curl` snippets.
- **Safe by Default & Internationalized**
  - Secret parameters (`--api-key`, `--hf-token`, `--connect-code`) are **never** written to `state.json` or exported presets.
  - Pre-launch validation for paths, TCP port conflicts, JSON fields, speculative draft dependencies, and public-bind/privileged-tool warnings.
  - Built-in **English** and **简体中文** hot-swappable locales (`rust-i18n`, baked into the single binary).

---

## Building from Source

### Prerequisites

- Rust `1.100+` (`edition = "2024"`)
- **Ubuntu 24.04 / Debian Linux** minimal graphics dev libraries (no GTK3 or WebKit required):

```bash
sudo apt update && sudo apt install -y \
  build-essential clang pkg-config \
  libfontconfig-dev libfreetype-dev \
  libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libx11-xcb-dev \
  libvulkan-dev libvulkan1 mesa-vulkan-drivers \
  libssl-dev libzstd-dev
```

- **macOS**: Xcode Command Line Tools (`Metal` + `CoreText`, no extra packages).
- **Windows**: Visual Studio Build Tools (`MSVC` + `DirectX`, no extra packages).

### Build & Run

```bash
# Run core unit & integration tests (headless, zero GUI dependencies)
cargo test -p llamabay-core

# Run GUI headless integration tests
cargo test -p llamabay --features test-support

# Build release single binary
cargo build --release -p llamabay
./target/release/llamabay
```

### CLI Options

```text
llamabay [OPTIONS]
  --state-dir <DIR>     Override configuration/cache directory
  --preset <FILE>       Load a JSON preset file on startup
  --locale <en|zh-CN>   Override interface language
  -V, --version         Print version and exit
  -h, --help            Print help and exit
```

### Keyboard Shortcuts

- `F5` — Start server
- `Shift+F5` — Stop server
- `Ctrl+F` / `Cmd+F` — Focus parameter search
- `Ctrl+L` / `Cmd+L` — Clear logs
- `Ctrl+Shift+C` / `Cmd+Shift+C` — Copy generated command

---

## Roadmap (Phase 2 — v0.2)

- Native Router Mode (`--models-preset models.ini`) bidirectional visual editor (zero lock-in, directly edits standard `llama-server` INI files)
- Interactive multi-GPU device selector & `--tensor-split` helper
- Optional minimize-to-system-tray background mode
- Prebuilt 3-OS GitHub Release single binaries (Windows x64, macOS arm64/x64, Linux x64) with `SHA256SUMS`

---

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
