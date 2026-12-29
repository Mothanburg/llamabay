## Summary

<!-- Briefly describe what this PR changes and why. -->

## Related Issue

<!-- Fixes #... -->

## Verification Checklist

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets --features test-support --locked -- -D warnings`
- [ ] `cargo test -p llamabay-core --locked`
- [ ] `cargo test -p llamabay --features test-support --locked`
- [ ] Updated both `locales/en.yml` and `locales/zh-CN.yml` if any user-facing strings changed
- [ ] Verified no secrets are persisted to disk or exposed in default previews
- [ ] Listed affected operating systems and architectures, test evidence and remaining gaps
- [ ] Checked packaging, exact file lists, target matrix and notices if distribution changed
- [ ] Updated both READMEs and relevant developer documentation
- [ ] Removed keys, tokens and private paths from logs and screenshots
