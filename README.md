# LlamaBay

[![CI](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml/badge.svg)](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Mothanburg/llamabay?include_prereleases)](https://github.com/Mothanburg/llamabay/releases)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

**English** | [简体中文](README.zh-CN.md)

A lightweight, cross-platform desktop GUI launcher for [`llama.cpp`](https://github.com/ggml-org/llama.cpp) servers (`llama serve`, `llama-server`, and compatible forks), built in Rust with [`gpui-kit`](https://github.com/longbridge/gpui-kit).

Distributed as a single native executable — no Python, Node.js, Electron, or WebView required. LlamaBay does not bundle `llama.cpp` or reinvent a chat UI; it focuses on configuring, validating, starting, monitoring, and stopping your local server cleanly.

![Qwen3 Embedding running locally with GGUF metadata and live logs](docs/screenshots/running.png)

| Search in dark mode | API addresses and redacted command |
| --- | --- |
| ![Filter by cache type](docs/screenshots/search.png) | ![Test an authenticated endpoint](docs/screenshots/api.png) |

---

## Download

Check the [latest stable release](https://github.com/Mothanburg/llamabay/releases/latest) or use the versioned download links below.

> **Linux compatibility** — v0.1.1 targets glibc 2.31 or later. v0.1.0 requires 2.43. Check with `getconf GNU_LIBC_VERSION`. See the [source build instructions](#build) for development dependencies.

| Platform | Archive | Contents |
| :--- | :--- | :--- |
| Windows x64 | [`llamabay-v0.1.1-x86_64-pc-windows-msvc.zip`](https://github.com/Mothanburg/llamabay/releases/download/v0.1.1/llamabay-v0.1.1-x86_64-pc-windows-msvc.zip) | `llamabay.exe`, license notices |
| macOS (Apple Silicon) | [`llamabay-v0.1.1-aarch64-apple-darwin.tar.gz`](https://github.com/Mothanburg/llamabay/releases/download/v0.1.1/llamabay-v0.1.1-aarch64-apple-darwin.tar.gz) | `LlamaBay.app`, license notices |
| Linux x64 | [`llamabay-v0.1.1-x86_64-unknown-linux-gnu.tar.gz`](https://github.com/Mothanburg/llamabay/releases/download/v0.1.1/llamabay-v0.1.1-x86_64-unknown-linux-gnu.tar.gz) | `llamabay`, `llamabay.desktop`, `llamabay.svg`, license notices |
| Checksums | [`SHA256SUMS.txt`](https://github.com/Mothanburg/llamabay/releases/download/v0.1.1/SHA256SUMS.txt) | SHA-256 digests for all release archives |

These packages are unsigned and have no macOS notarization. Download your archive and `SHA256SUMS.txt` from the same release. Compare the digest with the entry for that filename. Discard the archive if they differ. A matching digest checks file integrity only.

| Platform | Verify one archive |
| --- | --- |
| Linux | `sha256sum llamabay-v0.1.1-x86_64-unknown-linux-gnu.tar.gz` |
| macOS | `shasum -a 256 llamabay-v0.1.1-aarch64-apple-darwin.tar.gz` |
| PowerShell | `Get-FileHash .\llamabay-v0.1.1-x86_64-pc-windows-msvc.zip -Algorithm SHA256` |

Windows SmartScreen or macOS Gatekeeper may warn about an unrecognized publisher. Check the download source and checksum. If in doubt, build from source and keep system protections enabled.

Extract the archive. Launch `llamabay.exe` on Windows or move `LlamaBay.app` to Applications on macOS. On Linux, run `./llamabay` or install the binary, menu entry and icon from the extracted folder. Include `$HOME/.local/bin` in the desktop session’s `PATH`.

```bash
install -Dm755 llamabay "$HOME/.local/bin/llamabay"
install -Dm644 llamabay.desktop "$HOME/.local/share/applications/llamabay.desktop"
install -Dm644 llamabay.svg "$HOME/.local/share/icons/hicolor/scalable/apps/llamabay.svg"
```

---

## Quick Start

1. Download a [llama.cpp build](https://github.com/ggml-org/llama.cpp/releases) for your OS and CPU architecture. Choose a CPU build if unsure, or a GPU build matching your hardware and drivers. Extract the whole archive to keep the libraries together.
2. Open LlamaBay. The unified `llama` program needs a server subcommand. Standalone `llama-server` runs directly. Leave **Mode** on **Auto**. If your desktop has a different `PATH` from your shell, browse to the executable or paste its absolute path and re-probe. On Linux the file chooser needs a working desktop portal and backend.
3. Drop a GGUF onto the model field or configure a remote source under **Advanced Parameters**. Pair the matching `mmproj` if your vision model needs one. The default listener is `127.0.0.1:9931`. Set an API key before opening access beyond this computer.
4. Press **Start server** (`F5`). When ready, open WebUI or use **Validation & API**. If authentication is enabled, set `LLAMA_API_KEY` in your shell before running the copied curl command. **Command Preview** reflects the next launch. Live addresses, alias and authentication settings stay attached to the running process.
5. Press `Shift+F5` to stop. Closing the app also stops its managed process. Auto prefers `serve-child` when the unified executable advertises it and its server help passes validation. Explicit `serve` or `server` modes can leave a [shared background router](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md#service-mode-run-as-daemon) running. LlamaBay does not terminate independently managed services.

### Presets and troubleshooting

Use **More → Save Preset** to export JSON. Load it via **More → Load Preset** or `llamabay --preset "my model.json"`. Review unfamiliar executable paths before approving a switch. Re-enter secrets after loading. Relative model paths use the launcher working directory.

| Symptom | What to check |
| --- | --- |
| No Linux window appears | Run `./llamabay` in a terminal. For `No GPU adapter`, check your graphical session and Vulkan driver. A compatible glibc alone does not guarantee rendering. |
| Port in use | Choose a free port from 1 to 65535. Check for an existing server or shared router. |
| Model fails to load | Read the last error in Live Logs. Verify the GGUF download, model path, projector and server version. |
| Out of memory | Reduce GPU offload layers, context size or concurrent requests. Try a smaller quantization. |
| Health check fails | HTTP 503 means loading. For 401/403 verify the prefix and API key. Retry checks the running settings. Restart to apply edits. Authenticated probes send keys only to loopback. |
| WebUI returns 401 even though the server is ready | LlamaBay opens the URL without credentials. With an API prefix, some builds also protect the WebUI page. Use an authenticated API client or a browser configured to send the bearer token only to that server. Keep the key out of the URL. |
| Logs look empty | Clear the filter and check the matched line count. |

---

## Supported Platforms & Tested `llama.cpp` Versions

| Platform | Support | Notes |
| :--- | :--- | :--- |
| Windows 10/11 (x64) | Prebuilt binary & source | Native DirectX rendering; Win32 Job Object process cleanup |
| macOS 13+ (Apple Silicon) | Prebuilt `.app` & source | Native Metal / CoreText rendering; macOS Intel supported via source build |
| Linux (x64) | Prebuilt binary & source | Wayland / X11 + Vulkan (or Mesa); requires standard system libraries (`libxcb`, `libxkbcommon`, `libxkbcommon-x11`, `libvulkan`, `libfontconfig`) |

| Server | Verified coverage |
| --- | --- |
| `llama` b13499 on Linux x64 | Qwen3 Embedding 0.6B Q8_0 on CPU, authenticated health checks under `/local`, embedding inference, stop and restart |
| Legacy standalone `llama-server` and `ik_llama.cpp` | Help-text parsing fixtures only |

In v0.1.1 testing, LlamaBay opened a window and ran authenticated CPU embedding requests before and after a server restart on Ubuntu 20.04.6 and 24.04 virtual desktops. On 20.04 the container's Mesa 21.2 software renderer failed to create a window. A test-only SwiftShader Vulkan driver worked. Graphics drivers are not bundled.

Native Windows and macOS desktop interaction, GPU inference and chat remain unverified. [Report compatibility results](https://github.com/Mothanburg/llamabay/issues/new?template=compatibility.yml) with your OS, server build and backend.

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
  - Each launch snapshots the validated command and live API endpoints. Edits update the next launch preview.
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
  LlamaBay links dynamically against standard desktop graphics and system libraries (`libxcb`, `libxkbcommon`, `libxkbcommon-x11`, `libwayland-client`, `libvulkan`, `libfontconfig`, `libfreetype`). No GTK, Qt, Electron, or WebKit runtime is needed.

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

<a id="build"></a>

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
cargo test -p llamabay-core --locked

# GUI headless integration tests
cargo test -p llamabay --features test-support --locked

# Release build
cargo build --release --locked -p llamabay
./target/release/llamabay
```

Read the [community guidelines](CODE_OF_CONDUCT.md), [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md).

---

## Roadmap

**v0.1.1** improves Linux compatibility and adds native package checks and draft recovery. See the [release guide](docs/RELEASING.md).

**Planned for v0.2**

- Native Router Mode (`--models-preset models.ini`) bidirectional comment-preserving visual editor
- Interactive multi-GPU device selector and `--tensor-split` ratio helper
- Optional minimize-to-system-tray background mode

---

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
Third-party dependency and icon attributions are listed in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
