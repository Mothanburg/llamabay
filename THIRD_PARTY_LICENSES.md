# Third-Party Licenses

LlamaBay itself is dual-licensed under the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.

Distributed binaries of LlamaBay incorporate open-source software and icon assets from third parties. The sections below summarize the direct dependencies, bundled icon assets, and notable transitive license categories present in the locked dependency graph (`Cargo.lock`).

---

## Direct Rust Dependencies

| Crate | Version | License | Repository |
| :--- | :--- | :--- | :--- |
| `directories` | 6.0.0 | MIT OR Apache-2.0 | <https://github.com/soc/directories-rs> |
| `gpui-kit` | 1.1.0 | Apache-2.0 | <https://github.com/longbridge/gpui-kit> |
| `libc` | 0.2.192 | MIT OR Apache-2.0 | <https://github.com/rust-lang/libc> |
| `open` | 5.4.5 | MIT | <https://github.com/Byron/open-rs> |
| `rust-i18n` | 4.2.4 | MIT | <https://github.com/longbridge/rust-i18n> |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | <https://github.com/serde-rs/serde> |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | <https://github.com/serde-rs/json> |
| `shlex` | 1.3.0 | MIT OR Apache-2.0 | <https://github.com/comex/rust-shlex> |
| `sys-locale` | 0.3.2 | MIT OR Apache-2.0 | <https://github.com/1Password/sys-locale> |
| `ureq` | 3.6.0 | MIT OR Apache-2.0 | <https://github.com/algesten/ureq> |
| `windows-sys` | 0.59.0 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |

*(Dev-only test dependency: `tempfile 3.27.0`, MIT OR Apache-2.0.)*

---

## Bundled Icon Assets (Lucide Icons)

LlamaBay embeds a subset of 27 SVG icons from [Lucide](https://lucide.dev/) via `gpui-kit` / `gpui-component-assets`.

```text
ISC License

Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2022 as part of
Feather (MIT). All other copyright (c) for Lucide are held by Lucide Contributors 2022.

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```

---

## Transitive Dependency License Summary

The vast majority of transitive Rust crates in `Cargo.lock` are licensed under `MIT`, `Apache-2.0`, or `MIT OR Apache-2.0` (including the GPUI rendering framework and `gpui-component` crates under `Apache-2.0`).

Other licenses present in the locked transitive graph include:

- **MPL-2.0:** `option-ext 0.2.0` (dependency of `directories`), `dwrote 0.11.5` (Windows DirectWrite text backend via GPUI), and build-time `cbindgen`. Under MPL-2.0, source code for these unmodified crates is publicly available from crates.io and their upstream repositories.
- **ISC / BSD-2-Clause / BSD-3-Clause / Zlib / 0BSD / CC0-1.0 / Unlicense / BSL-1.0 / CDLA-Permissive-2.0 / Unicode-3.0:** Used by networking, TLS, cryptography, compression, platform bindings, and Unicode crates such as `rustls`, `rustls-webpki`, `ring`, `aws-lc-rs`, `libloading`, `inotify`, `objc2-*`, `zlib-rs`, `foldhash`, and `slotmap`.
- **Dual-licensed crates with permissive options:** Crates such as `self_cell` (`Apache-2.0 OR GPL-2.0-only`) and `r-efi` (`MIT OR Apache-2.0 OR LGPL-2.1-or-later`) are used strictly under their permissive `Apache-2.0` / `MIT` license terms. No GPL-only or AGPL-only crates are linked.

To inspect the complete, exact license metadata for every crate in your build, run:

```bash
cargo metadata --format-version 1 --locked
```
