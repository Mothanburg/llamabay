# Changelog

All notable changes to LlamaBay will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1] - Unreleased

### Fixed
- Print the window initialization error and exit if the graphics adapter cannot create a window.
- Build Linux x64 packages on Ubuntu 20.04 and reject dependencies on glibc newer than 2.31. The v0.1.0 Linux download requires glibc 2.43.
- Identify the repository explicitly when creating GitHub drafts and verify the existing tag.

### Added
- Unpack and start each platform package before uploading. Test the Linux archive on both Ubuntu 20.04 and 24.04.
- Verify workflows in CI, recover draft releases from checked artifacts, and document the process.
- Add a compatibility report form, community guidelines and dependency update schedules.

## [0.1.0] - 2026-12-28

Initial public release of LlamaBay — a cross-platform native GUI launcher for `llama.cpp` server built with Rust and `gpui-kit`.

### Added
- **Runtime `--help` introspection & parameter catalog:** Automatically detects unified `llama serve`, standalone `llama-server`, and compatible forks (including indented and custom-section `--help` layouts), layering curated overlays and ~160 bilingual parameter titles with clean `--flag` + summary fallback for uncurated flags and an **Upgrade Flag Diff** banner for deprecated/removed flags.
- **Streamlined two-tier UI:** Responsive single-row header with overflow menu, first-run binary onboarding card, single model selector with GGUF metadata inspection and sibling `*mmproj*.gguf` pairing, common-settings card, collapsible advanced parameter browser with instant search (`Ctrl/Cmd+F`), and collapsible extra CLI arguments.
- **Immutable `LaunchPlan` & non-blocking async execution:** Runs binary probing (10s timeout + cancellation), `--list-devices` enumeration, GGUF inspection, debounced validation, debounced auto-save, and server shutdown off the GUI thread; isolates live running API endpoints from subsequent draft edits.
- **Cross-platform process supervision & virtualized logs:** Unified lifecycle state machine (`Stopped`, `Starting`, `Loading`, `Ready`, `Unhealthy`, `Stopping`, `Failed`) with `run_id` event isolation, `/health` polling, 5,000-line virtualized ANSI-stripped log viewer, and cleanup via Win32 Job Objects (Windows) and process groups + `PR_SET_PDEATHSIG` (Unix/Linux).
- **Presets, CLI options & localization:** Strict CLI options (`--preset`, `--state-dir`, `--locale`, `--version`, `--help`), corrupt `state.json` automatic backup (`state.json.corrupt.<timestamp>`), hot-swappable English and Simplified Chinese locales tracked via `build.rs`, and explicit bundling of all 27 Lucide SVG icons.
- **3-OS CI & Release automation:** GitHub Actions CI across Linux, macOS, and Windows plus automated tagged release packaging (Windows `.zip`, macOS Apple Silicon `LlamaBay.app` `.tar.gz`, Linux `.tar.gz` with `.desktop`, and `SHA256SUMS.txt`).

### Fixed
- Filtered resets preserve hidden values and group resets preserve the model. Both Reset All actions require confirmation.
- Local probes support authenticated API prefixes, reject redirects and reuse the running configuration on retry.
- External browser launch, preset I/O and process creation run in the background. Automatic mode prefers a verified foreground server when available.
- Validation covers extra model sources, remote Hugging Face filenames, invalid GGUF signatures and non-loopback listeners.
- The small-window layout, scrollable API drawer, log filtering and direct error navigation now work down to 640×480.

### Security
- Secret flags (`--api-key`, `--hf-token`, `-hft`, `--connect-code`) are stripped before persisting `state.json` or exporting presets (including from Extra CLI Arguments and unparseable raw args) and masked in command previews and default clipboard copy.
- GUI and CLI preset import prompts for explicit confirmation before probing or switching to an unfamiliar executable path.
- Pre-launch warnings flag non-loopback binds without `--api-key` and privileged/experimental server options.
