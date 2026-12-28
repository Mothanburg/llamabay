# Contributing to LlamaBay

Thank you for your interest in contributing to LlamaBay!

## Project Philosophy

LlamaBay aims to stay a fast, focused, cross-platform native launcher for `llama.cpp` server:

- **Single native binary** (Rust + `gpui-kit`), avoiding heavy runtimes such as Electron, Python, Node.js, or Tokio.
- **No reinventing solved wheels:** LlamaBay intentionally does **not** embed a chat UI, a model store/downloader, or a custom multi-model proxy.
- **Dynamic `--help` introspection first:** Parameter support should continue to derive from the local `llama.cpp` binary's `--help` output, with curated overlays reserved for high-frequency controls and localized labels.

Before opening a large feature PR, please open an issue to align on scope and design.

## Workspace Layout

- `crates/llamabay-core/` — Headless domain engine: binary probing, `--help` introspection, catalog & curated overlays, GGUF header reader, immutable `LaunchPlan`, validator, state/preset persistence, and process supervision.
- `crates/llamabay/` — Desktop GUI built with `gpui-kit` (header, launcher bar, parameter browser, virtualized log drawer, dialogs, and bundled icon assets).
- `locales/` — `en.yml` and `zh-CN.yml` translation files (tracked automatically via `crates/llamabay-core/build.rs`).
- `packaging/` — Platform packaging metadata (such as Linux `.desktop` entries).

## Development Setup

- Install Rust `1.100+` (`edition = "2024"`).
- On **Ubuntu / Debian Linux**, install minimal graphics development libraries:

```bash
sudo apt update && sudo apt install -y \
  build-essential clang pkg-config \
  libfontconfig-dev libfreetype-dev \
  libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libx11-xcb-dev \
  libvulkan-dev libvulkan1 mesa-vulkan-drivers \
  libssl-dev libzstd-dev
```

## Verification Checklist

Please run all checks locally before opening a pull request:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --features test-support --locked -- -D warnings
cargo test -p llamabay-core --locked
cargo test -p llamabay --features test-support --locked
```

For workflow changes, run `actionlint` and `python3 -m unittest discover -s scripts -p 'test_*.py'`. See [release and recovery instructions](docs/RELEASING.md) for native package checks. Please follow our [community guidelines](CODE_OF_CONDUCT.md).

## Localization Guidelines

- Add every new UI or parameter key to **both** `locales/en.yml` and `locales/zh-CN.yml` with double-quoted values.
- Never repeat the raw `--flag` inside a curated title (e.g. write `"显存自动拟合"`, not `"显存自动拟合 (--fit)"`).
- `crates/llamabay-core/tests/i18n_tests.rs` automatically verifies YAML key parity, compiled runtime translation lookup, and referenced-key coverage across both crates.

## License

By contributing, you agree that your contributions will be dual-licensed under `MIT OR Apache-2.0`.
