# Native desktop targets

The [target manifest](../packaging/targets.json) defines the next release matrix. These are build and compatibility goals. See the [download table](../README.md#download) for published assets.

| Target | Native environment | Minimum target | v0.1.1 download |
| --- | --- | --- | --- |
| `x86_64-pc-windows-msvc` | Intel or AMD Windows | Windows 10 | Yes |
| `aarch64-pc-windows-msvc` | ARM64 Windows, including Snapdragon | Windows 11 | No |
| `x86_64-unknown-linux-gnu` | Intel or AMD Linux | glibc 2.31 | Yes |
| `aarch64-unknown-linux-gnu` | 64-bit ARM Linux | glibc 2.31 | No |
| `aarch64-apple-darwin` | Apple Silicon | macOS 13 | Yes |
| `x86_64-apple-darwin` | Intel Mac | macOS 13 | No |

## Runtime requirements

- Install a matching [llama.cpp](https://github.com/ggml-org/llama.cpp/releases) build separately. Check its CPU instruction set, GPU backend and driver requirements independently.
- Linux needs X11 or Wayland, a working Vulkan adapter, fontconfig, libxcb, libxkbcommon and libxkbcommon-x11. Check `getconf GNU_LIBC_VERSION` and `ldd ./llamabay`. For file dialogs, install xdg-desktop-portal and the backend for your desktop session. A compatible glibc alone does not guarantee a usable graphics driver.
- Windows uses Direct3D 11 and Job Objects. Choose ARM64 on ARM Windows. Running an x64 build under emulation does not validate ARM64.
- Each macOS archive has a single-architecture Metal app. Check `uname -m` in a native terminal. Builds may have an ad hoc linker signature. There is no Developer ID signing or notarization.
- FreeBSD remains unsupported. GPUI has some FreeBSD platform routing, but the locked rendering and desktop dependencies, process supervision and native package checks still require a separate port and validation. Linux glibc packages are unsuitable for native FreeBSD.

## Verification evidence

Use the [CI runs](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml) and [Release runs](https://github.com/Mothanburg/llamabay/actions/workflows/release.yml) for a specific commit. Every target must pass native check, core and headless GUI tests, archive validation and CLI smoke tests before the set can ship. Record desktop evidence separately.

- **Linux x64, v0.1.1** — Ubuntu 20.04.6 and 24.04 virtual desktops, `llama` b13499, Qwen3 Embedding 0.6B Q8_0 on CPU, authenticated health and embeddings before and after restart. Ubuntu 20.04's Mesa 21.2 software adapter failed to open the window. A test-only SwiftShader Vulkan driver worked.
- **Linux x64, development build** — The Ubuntu 20.04 package required at most GLIBC_2.30 and passed CLI and headless exit checks on 20.04 and 24.04. On Ubuntu 24.04.5 with Xvfb and Mesa lavapipe (software Vulkan), a standalone server built from llama.cpp b6500 sources loaded the same model on CPU using Chinese paths with spaces. F5, Shift+F5, authenticated requests under `/local`, two 1,024-component embeddings across restart, saved-state key filtering and window-close cleanup passed.
- **Windows, macOS and Linux ARM64** — Desktop interaction and CPU inference remain unverified. Real GPU rendering, GPU inference and chat have no coverage in these results.

## Desktop checklist

Use a new `--state-dir`, loopback, a temporary key and a matching server. Record commit, OS version, CPU, display protocol, GPU, driver, renderer, server revision, model, backend and pass/fail/untested for each item. Report reproducible failures in the [compatibility form](https://github.com/Mothanburg/llamabay/issues/new?template=compatibility.yml). Remove temporary data and confirm all processes stopped.

| ID | Check |
| --- | --- |
| D01 | Launch a clean profile and confirm a visible window |
| D02 | Switch between English and Chinese and inspect layout |
| D03 | Choose an executable and a GGUF in the native picker |
| D04 | Use Chinese characters and spaces in both paths |
| D05 | Discover local server help and version |
| D06 | Save, restart and confirm configuration |
| D07 | Verify key removal in saved state and default preview |
| D08 | Start and check PID, logs and status |
| D09 | Verify authenticated health under an API prefix |
| D10 | Send a CPU embedding request and verify a nonempty vector |
| D11 | Open WebUI in the default browser |
| D12 | Stop, verify port release, restart and repeat the request |
| D13 | Close the window with a running server and verify cleanup |
| D14 | Check fonts, resizing, scaling, shortcuts and Chinese input |
