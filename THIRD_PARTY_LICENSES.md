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
| `shlex` | 2.0.1 | MIT OR Apache-2.0 | <https://github.com/comex/rust-shlex> |
| `sys-locale` | 0.3.2 | MIT OR Apache-2.0 | <https://github.com/1Password/sys-locale> |
| `ureq` | 3.6.0 | MIT OR Apache-2.0 | <https://github.com/algesten/ureq> |
| `windows-sys` | 0.101.0 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> |

*(Dev-only test dependency: `tempfile 3.27.0`, MIT OR Apache-2.0.)*

---

## Bundled Icon Assets (Lucide Icons)

The SVG icons bundled through `gpui-kit-assets 1.1.0` carry the following complete notice from `LICENSE-LUCIDE`.

```text
ISC License

Copyright (c) 2026 Lucide Icons and Contributors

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

---

The following Lucide icons are derived from the Feather project:

airplay, alert-circle, alert-octagon, alert-triangle, aperture, arrow-down-circle, arrow-down-left, arrow-down-right, arrow-down, arrow-left-circle, arrow-left, arrow-right-circle, arrow-right, arrow-up-circle, arrow-up-left, arrow-up-right, arrow-up, at-sign, calendar, cast, check, chevron-down, chevron-left, chevron-right, chevron-up, chevrons-down, chevrons-left, chevrons-right, chevrons-up, circle, clipboard, clock, code, columns, command, compass, corner-down-left, corner-down-right, corner-left-down, corner-left-up, corner-right-down, corner-right-up, corner-up-left, corner-up-right, crosshair, database, divide-circle, divide-square, dollar-sign, download, external-link, feather, frown, hash, headphones, help-circle, info, italic, key, layout, life-buoy, link-2, link, loader, lock, log-in, log-out, maximize, meh, minimize, minimize-2, minus-circle, minus-square, minus, monitor, moon, more-horizontal, more-vertical, move, music, navigation-2, navigation, octagon, pause-circle, percent, plus-circle, plus-square, plus, power, radio, rss, search, server, share, shopping-bag, sidebar, smartphone, smile, square, table-2, tablet, target, terminal, trash-2, trash, triangle, tv, type, upload, x-circle, x-octagon, x-square, x, zoom-in, zoom-out

The MIT License (MIT) (for the icons listed above)

Copyright (c) 2013-present Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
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
