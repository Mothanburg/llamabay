# Releasing LlamaBay

## Prepare a candidate

1. Bump the workspace version in `Cargo.toml`, update the two local packages in `Cargo.lock`, and date the release entry in `CHANGELOG.md`. Keep the README download links on a published release until the new version is public.
2. Run the [contributor checks](../CONTRIBUTING.md) and push the reviewed commit to `main`. Check the CI run for that exact commit.
3. In Actions, choose **Release → Run workflow**, select the commit's branch and keep **dry_run** checked. Alternatively push the same commit to a temporary branch such as `release-check/0.1.1`. Both produce test artifacts only. Remove the temporary branch after verification.
4. Check the three archives and `SHA256SUMS.txt` from the same run. Each native runner extracts the archive, checks the exact file list and license notices and starts the bundled executable with `--version` and `--help`. These checks do not exercise a desktop or model inference.
5. On each available desktop, test a clean launch, a local GGUF, authenticated health under a prefix, WebUI, stop, exit and restart. Record the OS, server build, backend and any untested cases.

Keep only the application and the three license files (`LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_LICENSES.md`) in each package. Linux also ships the desktop entry and SVG icon. The macOS app includes its plist and icon. Link the quick start guides from the release notes.

Actions keeps trial archives and their checksums for 3 days. Tag builds keep them for 7 days for draft recovery. These limits do not affect public release downloads.

## Linux compatibility

The x64 package targets glibc 2.31. The Linux build runs inside Ubuntu 20.04 on a newer host. The image is a build environment only. Use a maintained OS with security updates for everyday use.

On an x86-64 Linux host with Docker and stable Rust, run `bash scripts/linux-release.sh build` at the repository root. Cargo fetches locked sources on the host. The offline container builds `target/focal/release/llamabay`. Use this binary for packaging. A native build on a newer host may require a newer glibc.

The workflow checks the highest glibc version required by the packaged ELF and runs the package on both Ubuntu 20.04 and 24.04. To repeat the checks locally after building the image, place the archive in `dist/` and run the following commands with its actual name and version.

```bash
archive=dist/llamabay-v0.1.1-dryrun-x86_64-unknown-linux-gnu.tar.gz
bash scripts/linux-release.sh test "$archive" 0.1.1
python3 scripts/check_package.py "$archive" 0.1.1
```

## Tag and publish

After approval, tag the verified commit. Replace the example version and commit with the reviewed values.

```bash
git tag -a v0.1.1 <verified-commit> -m "LlamaBay v0.1.1"
git push origin refs/tags/v0.1.1
```

The Release workflow verifies the tag against Cargo, rebuilds and checks all three archives, generates checksums and creates a draft from the matching changelog entry. It compares the SHA-256 of all four uploaded assets with GitHub’s stored digests. Inspect all four uploaded files, the notes, platform requirements and signing status. A maintainer publishes the draft manually. Check anonymous downloads and checksums, then update both README download tables and examples to the published version.

## Recover a failed draft

- If a build or checksum job failed, fix the underlying failure first. Retry a transient failure from the original Release run.
- If all four artifacts exist and draft creation failed, check Releases for an existing draft or public version. Inspect partial uploads manually. The recovery workflow refuses to replace an existing release.
- If there is no release, choose **Actions → Recover release draft → Run workflow** on the default branch. Enter the original tag and the numeric run ID from the tag-triggered Release URL. This separate workflow checks the source repository, event, tag, commit, filenames and SHA-256 sums. It never publishes.
- Expired artifacts, failed integrity checks or a changed tag require investigation. Never move a published tag to deliver a fix. Use a new patch version.
