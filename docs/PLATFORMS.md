# Native desktop targets

The [target manifest](../packaging/targets.json) defines the native builds and their compatibility targets. Use the [download guide](../README.md#download) to match an archive to your CPU. Check the [release page](https://github.com/Mothanburg/llamabay/releases/latest) for available assets.

| Target | Native environment | Minimum target |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | Intel or AMD Windows | Windows 10 |
| `aarch64-pc-windows-msvc` | ARM64 Windows, including Snapdragon | Windows 11 |
| `x86_64-unknown-linux-gnu` | Intel or AMD Linux | glibc 2.31 |
| `aarch64-unknown-linux-gnu` | 64-bit ARM Linux | glibc 2.31 |
| `aarch64-apple-darwin` | Apple Silicon | macOS 13 |
| `x86_64-apple-darwin` | Intel Mac | macOS 13 |

## Runtime requirements

- Install a matching [llama.cpp](https://github.com/ggml-org/llama.cpp/releases) build separately. Check its CPU instruction set, GPU backend and driver requirements independently.
- Linux needs X11 or Wayland, a working Vulkan adapter, fontconfig, libxcb, libxkbcommon and libxkbcommon-x11. Check `getconf GNU_LIBC_VERSION` and `ldd ./llamabay`. For file dialogs, install xdg-desktop-portal and the backend for your desktop session. A compatible glibc alone does not guarantee a usable graphics driver.
- Windows uses Direct3D 11 and Job Objects. Choose ARM64 on ARM Windows. Running an x64 build under emulation does not validate ARM64.
- Each macOS archive has a single-architecture Metal app. Check `uname -m` in a native terminal. Builds may have an ad hoc linker signature. There is no Developer ID signing or notarization.
- FreeBSD remains unsupported. GPUI has some FreeBSD platform routing, but the locked rendering and desktop dependencies, process supervision and native package checks still require a separate port and validation. Linux glibc packages are unsuitable for native FreeBSD.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| Unsupported executable format | Match x64 to `x86_64` and ARM64 to `aarch64`. Check both the launcher and the server. |
| No window or GPU adapter on Linux | Start from a terminal. Check the graphical session and Vulkan driver. Some software adapters cannot create a window. |
| File chooser does not appear on Linux | Check the desktop portal service and install a backend for the active desktop. |
| Server works in a terminal only | Set an absolute executable path and keep its shared libraries together. Desktop sessions can have a different PATH. |

## What verification covers

[CI](https://github.com/Mothanburg/llamabay/actions/workflows/ci.yml) checks each target on a native host and runs core and headless GUI tests. The [release workflow](https://github.com/Mothanburg/llamabay/actions/workflows/release.yml) checks archive contents, architecture, platform resources and command-line startup. The minimum targets above describe build requirements. A native runner can use a newer OS.

Desktop checks exercise a graphical session, file selection and process management. Inference checks additionally require a specific server, model and backend. Software rendering, hardware rendering, CPU embeddings and GPU chat each require separate evidence. Help parsing alone establishes no inference compatibility.

Consult the [release notes](https://github.com/Mothanburg/llamabay/releases) for results by version. To contribute results, use the [desktop checklist](RELEASING.md#desktop-checklist) and [compatibility form](https://github.com/Mothanburg/llamabay/issues/new?template=compatibility.yml).
