# Releasing LlamaBay

## Local native packaging

Start from a clean checkout with [development dependencies](../CONTRIBUTING.md) and Python 3.8+. Build on each native host. Keep the default Cargo target directory. Do not reuse an output directory from another trial.

On Linux x64 or AArch64, install Docker. The host fetches locked crates and passes a read-only registry, toolchain and source into an offline non-root Ubuntu 20.04 build. Each architecture uses a separate image and `target/focal/<triple>/release/llamabay`. A regular host build can require newer glibc.

On macOS, use a native terminal with Xcode tools. Run this sequence on each Linux and macOS host.

```bash
target=$(python3 scripts/targets.py native)
version=$(python3 scripts/targets.py version)
out=$(mktemp -d "$PWD/target-trial.XXXXXXXX")
if [ "$(uname -s)" = Linux ]; then
  bash scripts/linux-release.sh build
else
  MACOSX_DEPLOYMENT_TARGET=13.0 cargo build --release --locked -p llamabay
fi
archive=$(python3 scripts/package.py "$target" "v$version-dryrun" "$out")
if [ "$(uname -s)" = Linux ]; then
  bash scripts/linux-release.sh test "$archive" "$version"
fi
python3 scripts/check_package.py "$archive" "$version" "$target"
```

On either Windows architecture, run in PowerShell from the repository root. The script finds MSVC, selects the native SDK resource compiler and shader compiler where available, checks ARM64 LLVM and embeds the project icon.

```powershell
$target = python scripts/targets.py native
$version = python scripts/targets.py version
$out = Join-Path "target" ([guid]::NewGuid().ToString())
./scripts/windows.ps1 -Build
$archive = python scripts/package.py $target "v$version-dryrun" $out
python scripts/check_package.py $archive $version $target
```

Keep only the executable or app bundle and `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_LICENSES.md`. Linux includes the desktop file and SVG. The Mac bundle contains the executable, plist and ICNS. The checker executes the extracted binary, so use only trusted builds.

## Candidate gates

1. Prepare the workspace version, both workspace entries in Cargo.lock and a dated changelog entry for the next release. Move the changes under a dated `## [MAJOR.MINOR.PATCH] - YYYY-MM-DD` heading and retain `## [Unreleased]`. The README download guides always point to the latest stable release. Update them only when the instructions or platform matrix change.
2. Run the [contributor checks](../CONTRIBUTING.md), audit Cargo.lock and review dependency licenses. Check both `CI` and `Release` on a `release-check/**` branch. Alternatively choose **Release → Run workflow** with **dry_run** enabled. Manual builds can only produce artifacts.
3. Require every target in the manifest to pass both matrices. Check machine types, macOS deployment targets and both Linux glibc reports. Run the [desktop checks](#desktop-checklist) wherever hardware is available and report untested items explicitly.
4. Download every target archive and the checksum file from the same run. Record the run link, SHA, byte sizes and digests. On Linux, use an empty directory and the numeric run ID.

```bash
gh run download "$RUN_ID" --repo Mothanburg/llamabay --pattern 'release-*' --dir artifacts
mkdir verified
cp artifacts/release-*/* verified/
(cd verified && sha256sum -c SHA256SUMS.txt)
```

5. After review, integrate to main and repeat CI and a manual dry run at the final SHA. Trial artifacts expire after three days. Delete temporary verification branches after confirming the results.

## Tag and review the draft

Only a pushed version tag matching the workspace version can create an unpublished draft. After release approval, create an annotated tag on the verified commit and push just that tag. The workflow rebuilds every platform, verifies the exact archive set, generates sorted checksums and compares every uploaded digest with GitHub.

From a clean checkout of the verified main commit, confirm the local SHA and remote tag availability before tagging.

```bash
tag="v$(python3 scripts/targets.py version)"
git rev-parse HEAD
git ls-remote origin refs/heads/main "refs/tags/$tag"
```

Proceed only when main matches the verified SHA, the tag is unused and no release or draft exists for it.

```bash
git tag -a "$tag" -m "LlamaBay $tag" HEAD
git push origin "refs/tags/$tag"
```

Review the unpublished draft with an authenticated account. Download its assets into an empty directory, verify the full set against the tagged manifest and compare SHA-256 values with both the checksum file and GitHub digests. Check the release notes, tagged setup links, verification commands and signing disclosures. Record the tested environments and any gaps in the draft. Keep detailed run IDs, commit SHA, sizes and hashes in the release verification report.

## Manual publication

After maintainer review, publish the verified draft as the latest stable release. Check the latest release link, anonymous downloads and checksums. Keep historical assets unchanged.

## Recovery

- Retry transient failures in the original run. Investigate failed integrity checks, compiler errors and test failures before retrying. Never omit a target or mix artifacts across runs.
- Tag artifacts expire after seven days. For a failed draft with complete artifacts, check Releases for partial uploads first. Existing drafts and published releases are protected. Investigate partial drafts manually.
- On the default branch, run **Recover release draft** with the original tag and numeric tag-triggered Release run ID. Recovery checks repository, workflow, event, tag and SHA. It reads Cargo, changelog and platform data directly from that commit. Only explicitly supported tags predating the manifest can use the built-in legacy target set. Dry runs cannot be used.
- If artifacts have expired, rebuild from the original verified tag run where possible. Never move a published tag or replace published assets. Use a new patch release for corrections.

## Maintaining the matrix

Edit [targets.json](../packaging/targets.json) and review `python3 scripts/targets.py matrix`. For a new platform, extend host and runner validation, the explicit matrix test, binary inspection, native setup, packaging resources, license checks and both README tables. Preserve support for manifests already used in tags. Validate a full dry run and inspect the generated download table.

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
