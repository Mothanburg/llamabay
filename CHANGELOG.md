# Changelog

All notable changes to LlamaBay will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.2] - 2026-12-29

LlamaBay now ships native x64 and ARM64 builds for Windows, Linux and macOS. Choose the archive that matches your processor. Existing settings and presets work without migration.

### Added

- Native downloads for Windows ARM64, Linux AArch64 and Intel Macs.
- All six builds run core and headless GUI tests, then check the extracted application’s architecture, resources and command-line output.

### Fixed

- Linux can restart a loopback server while closed HTTP connections remain in TIME_WAIT.

### Security

- Updated the locked zbus dependencies for RUSTSEC-2026-0724.

### Changed

- Smaller archives contain the application, desktop integration files and license notices.
- The download guide explains how to select an archive. Each release lists its own download links and verification commands.

## [0.1.1] - 2026-12-28

The Linux x64 package now targets glibc 2.31, down from 2.43 in v0.1.0. We verified startup and local embedding inference on Ubuntu 20.04 and 24.04. A compatible graphics driver is still required. On Ubuntu 20.04 we used SwiftShader because the stock Mesa software renderer could not open a window.

### Fixed

- If the desktop cannot create a window, LlamaBay prints the graphics error to the terminal and exits. Previously the process could stay open without a visible window.
- GitHub draft creation resolves the repository explicitly and verifies the existing tag.

### Added

- The release pipeline checks the Linux binary's glibc requirements, then extracts each native package and runs `--version` and `--help`. Linux packages run on Ubuntu 20.04 and 24.04.
- Maintainers can recover a draft from verified artifacts. Users can report platform and server compatibility through a dedicated issue form.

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
