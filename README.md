# LlamaBay

[![CI](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml/badge.svg)](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Mothanburg/llamabay?include_prereleases)](https://github.com/Mothanburg/llamabay/releases)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

**English** | [简体中文](README.zh-CN.md)

A lightweight, cross-platform desktop GUI launcher for [`llama.cpp`](https://github.com/ggml-org/llama.cpp) servers (`llama serve`, `llama-server`, and compatible forks), built in Rust with [`gpui-kit`](https://github.com/longbridge/gpui-kit).

Distributed as a single native executable — no Python, Node.js, Electron, or WebView required. LlamaBay does not bundle `llama.cpp` or reinvent a chat UI; it focuses on configuring, validating, starting, monitoring, and stopping your local server cleanly.

---

## Download

Prebuilt binaries are published on [GitHub Releases](https://github.com/Mothanburg/llamabay/releases):

| Platform | Archive | Contents |
| :--- | :--- | :--- |
| Windows x64 | `llamabay-<version>-x86_64-pc-windows-msvc.zip` | `llamabay.exe`, license & docs |
| macOS (Apple Silicon) | `llamabay-<version>-aarch64-apple-darwin.tar.gz` | `LlamaBay.app`, license & docs |
| Linux x64 | `llamabay-<version>-x86_64-unknown-linux-gnu.tar.gz` | `llamabay`, `llamabay.desktop`, license & docs |
| Checksums | `SHA256SUMS.txt` | SHA-256 digests for all release archives |

> **Code Signing Note (v0.1.0):** Initial release builds are **unsigned and not notarized**.
> - **macOS:** After extracting `LlamaBay.app`, clear the quarantine attribute if Gatekeeper blocks launch: `xattr -dr com.apple.quarantine LlamaBay.app` (or right-click → *Open*).
> - **Windows:** SmartScreen may warn about an unrecognized publisher; select *More info → Run anyway* after verifying `SHA256SUMS.txt`.

---

## Quick Start

1. **Have `llama.cpp` installed:** Make sure `llama` (unified CLI) or `llama-server` is in your `PATH`, or keep its path handy.
2. **Open LlamaBay & pick a model:** LlamaBay detects your local binary and reads its `--help` output automatically. Choose a local `.gguf` file (if a matching `*mmproj*.gguf` vision projector sits in the same folder, LlamaBay offers one-click pairing) and adjust common settings such as Context Size, GPU Layers, or Port.
3. **Start the server:** Press **Start** (`F5`). Once `/health` reports ready, click **Open WebUI** or copy the OpenAI (`/v1`) / Anthropic Messages base URLs from the bottom drawer.

---

## Supported Platforms & Tested `llama.cpp` Versions

| Platform | Support | Notes |
| :--- | :--- | :--- |
| Windows 10/11 (x64) | Prebuilt binary & source | Native DirectX rendering; Win32 Job Object process cleanup |
| macOS 13+ (Apple Silicon) | Prebuilt `.app` & source | Native Metal / CoreText rendering; macOS Intel supported via source build |
| Linux (x64) | Prebuilt binary & source | Wayland / X11 + Vulkan (or Mesa); requires standard system libraries (`libxcb`, `libxkbcommon`, `libvulkan`, `libfontconfig`) |

**Tested `llama.cpp` targets:**
- Unified `llama` CLI (`llama serve`, tested with `b13499`)
- Standalone `llama-server` (including legacy flags such as `--mmap`, `--mlock`, `--model-draft`)
- Compatible forks (such as `ik_llama.cpp`) that follow `llama.cpp`'s standard `--help` formatting

---

## Key Features

- **Dynamic `--help` Introspection & Curated Labels**
  - Builds the parameter form directly from your local binary's `--help` output, reducing maintenance overhead as upstream flags evolve.
  - Combines ~160 curated English/Chinese parameter labels with clean fallback rendering (`--flag` + concise `--help` summary) for niche or fork-specific flags, plus an **Upgrade Flag Diff** banner when saved presets contain flags removed in a newer binary.
- **Fast GGUF Header Inspection & `mmproj` Detection**
  - Reads GGUF v2/v3 metadata headers asynchronously (skipping large tokenizer arrays) to show architecture, quantization, layers, context length, MoE experts, and file size.
  - Finds sibling `*mmproj*.gguf` vision projectors by filename first before falling back to lightweight header checks.
- **Responsive Async Architecture & Immutable Launch Plans**
  - Subprocess probing (10s timeout + cancel), GPU device enumeration (`--list-devices`), GGUF inspection, validation, debounced auto-save, and server shutdown all run off the GUI thread.
  - Every launch builds an immutable `LaunchPlan` snapshot, ensuring command preview, pre-launch validation, launched argv, and live API endpoints stay consistent even if you edit fields while a server is running.
- **Cross-Platform Process Supervision & Live Logs**
  - Manages server lifecycle states (`Stopped → Starting → Loading → Ready / Unhealthy → Stopping`) with `/health` polling and virtualized 5,000-line ANSI-stripped logs.
  - Cleans up child processes on exit via Win32 Job Objects on Windows and dedicated process groups (`setsid` + `killpg`, plus Linux `PR_SET_PDEATHSIG`) on Unix.
- **Safe Secret Handling & Bilingual UI**
  - Secret values (`--api-key`, `--hf-token`, `-hft`, `--connect-code`) are stripped before saving `state.json` or exporting presets — including when passed inside Extra CLI Arguments — and masked in command previews and default copy (with an explicit option to copy the full command).
  - Prompts for confirmation before probing an unfamiliar executable specified inside an imported preset.
  - Hot-swappable **English** and **简体中文** interface baked into the executable.

---

## Configuration Directory & FAQ

By default, LlamaBay stores `state.json` (and corrupt-file backups) in your OS configuration directory:

- **Linux:** `~/.config/llamabay/` (or `$XDG_CONFIG_HOME/llamabay/`)
- **macOS:** `~/Library/Application Support/io.github.Mothanburg.llamabay/`
- **Windows:** `%APPDATA%\Mothanburg\llamabay\config\`

You can override this location with `--state-dir <DIR>` or the `LLAMABAY_STATE_DIR` environment variable (useful for portable setups or multiple instances).

### Frequently Asked Questions

- **What happens if `state.json` becomes corrupted?**
  LlamaBay backs up the unreadable file to `state.json.corrupt.<timestamp>` in the same directory instead of overwriting it, starts with clean defaults, and shows a warning banner.
- **Why doesn't LlamaBay bundle `llama.cpp` or a built-in chat UI?**
  `llama.cpp` releases frequently with hardware-specific builds (CUDA, Vulkan, ROCm, Metal, SYCL) and already ships a capable built-in WebUI. Keeping LlamaBay decoupled lets you update `llama.cpp` independently and use any OpenAI/Anthropic client you prefer.
- **Which shared libraries are needed on Linux?**
  LlamaBay links dynamically against standard desktop graphics and system libraries (`libxcb`, `libxkbcommon`, `libwayland-client`, `libvulkan`, `libfontconfig`, `libfreetype`). No GTK, Qt, Electron, or WebKit runtime is needed.

---

## CLI Options & Keyboard Shortcuts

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
- `Ctrl+F` / `Cmd+F` — Focus parameter search (expands Advanced Parameters)
- `Ctrl+L` / `Cmd+L` — Clear logs
- `Ctrl+Shift+C` / `Cmd+Shift+C` — Copy command preview (redacted)

---

## Building from Source & Contributing

### Prerequisites

- Rust `1.100+` (`edition = "2024"`)
- **Ubuntu 24.04 / Debian Linux:**

```bash
sudo apt update && sudo apt install -y \
  build-essential clang pkg-config \
  libfontconfig-dev libfreetype-dev \
  libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libx11-xcb-dev \
  libvulkan-dev libvulkan1 mesa-vulkan-drivers \
  libssl-dev libzstd-dev
```

- **macOS:** Xcode Command Line Tools (`xcode-select --install`).
- **Windows:** Visual Studio Build Tools with the C++ desktop workload (MSVC).

### Build & Test

```bash
# Core domain tests (headless, no GUI dependencies)
cargo test -p llamabay-core

# GUI headless integration tests
cargo test -p llamabay --features test-support

# Release build
cargo build --release -p llamabay
./target/release/llamabay
```

Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md).

---

## Roadmap (v0.2)

- Native Router Mode (`--models-preset models.ini`) bidirectional comment-preserving visual editor
- Interactive multi-GPU device selector and `--tensor-split` ratio helper
- Optional minimize-to-system-tray background mode and custom application icons

---

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
Third-party dependency and icon attributions are listed in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
