# Security Policy

## Supported Versions

| Version | Supported |
| :--- | :--- |
| `0.1.x` | Yes |

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately through either of the following channels:

1. **GitHub Security Advisories (preferred):** Open a private advisory at <https://github.com/Mothanburg/llamabay/security/advisories/new>.
2. **Maintainer Email:** Send details to `James.Y.Hu@outlook.com` with `[LlamaBay Security]` in the subject line.

Please include:
- A description of the vulnerability and potential impact
- Steps to reproduce (OS, LlamaBay version, and relevant preset/input)
- Any suggested fix or mitigation, if available

We aim to acknowledge reports within 72 hours and provide an initial assessment or remediation timeline within 7 days.

## Security Design & Boundaries

LlamaBay is a local desktop launcher for external `llama.cpp` binaries. Its built-in safeguards include:

- **No secret persistence:** Sensitive flags (`--api-key`, `--hf-token`, `-hft`, `--connect-code`, and any catalog flag marked `secret`) are stripped before saving `state.json` or exporting JSON presets — including when provided inside Extra CLI Arguments. If Extra CLI Arguments fail shell parsing (e.g. unclosed quotes), the raw string is never written to disk.
- **Masked command previews:** Command previews and default clipboard copy mask secret values with `***`; copying the unmasked command requires an explicit user action.
- **Foreign executable confirmation:** Importing a preset through the GUI or `--preset` that points to a different executable prompts for explicit confirmation before probing or switching to that binary.
- **Pre-launch safety warnings:** LlamaBay warns when listening on a non-loopback address (such as `0.0.0.0`) without `--api-key` or `--api-key-file`, and when privileged/experimental flags (`--agent`, `--tools`, `--ui-mcp-proxy`, `--mcp-servers-config`, `--mcp-servers-json`, `--connect-code`, `--connect`) are enabled, including in extra arguments. Environment variables and server-side settings may change the actual listener or access policy.
- **Health checks** use a launch-time key only for literal loopback endpoints. The client bypasses proxies and refuses redirects. Review preset paths and arguments before starting. External processes may expose their arguments or log sensitive data.

**Out of scope:** Vulnerabilities inside `llama.cpp` itself or inside third-party GGUF models should be reported to their respective upstream maintainers.
