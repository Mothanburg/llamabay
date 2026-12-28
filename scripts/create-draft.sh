#!/usr/bin/env bash
set -euo pipefail
repo="${GITHUB_REPOSITORY:?}"
[[ $TAG =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ && $SOURCE_RUN =~ ^[0-9]+$ ]] || exit 1
sha=$(gh api "repos/$repo/commits/$TAG" --jq .sha)
run=$(gh api "repos/$repo/actions/runs/$SOURCE_RUN")
jq -e --arg tag "$TAG" --arg sha "$sha" --arg repo "$repo" '
  .path == ".github/workflows/release.yml" and .event == "push" and
  .head_repository.full_name == $repo and .head_branch == $tag and .head_sha == $sha
' <<< "$run" >/dev/null || { echo "Source run does not match the release tag" >&2; exit 1; }

if gh release view "$TAG" --repo "$repo" >/dev/null 2>&1; then
  echo "Release or draft already exists for $TAG. Inspect it before continuing." >&2
  exit 1
fi
[[ $1 == verify ]] && exit 0
[[ $1 == create ]] || exit 1

files=(
  "llamabay-$TAG-aarch64-apple-darwin.tar.gz"
  "llamabay-$TAG-x86_64-pc-windows-msvc.zip"
  "llamabay-$TAG-x86_64-unknown-linux-gnu.tar.gz"
)
cd dist
test "$(find . -mindepth 1 | wc -l)" -eq 4
sha256sum "${files[@]}" | cmp - SHA256SUMS.txt
cat > ../release_notes.md <<EOF
## LlamaBay $TAG

Desktop launcher for [llama.cpp](https://github.com/ggml-org/llama.cpp/releases). Install llama.cpp separately.
See the [changelog](https://github.com/$repo/blob/$TAG/CHANGELOG.md) and [setup guide](https://github.com/$repo/blob/$TAG/README.md#quick-start).

### Downloads

- Windows x64 — ${files[1]}
- macOS 13+ on Apple Silicon — ${files[0]}
- Linux x64 — ${files[2]}

Linux x64 requires glibc 2.31 or newer.

These packages are unsigned and have no macOS notarization. Download SHA256SUMS.txt from this release and match the digest for your archive before opening it.

- Windows PowerShell — Get-FileHash ${files[1]} -Algorithm SHA256
- macOS — shasum -a 256 ${files[0]}
- Linux — sha256sum ${files[2]}
EOF
gh release create "$TAG" "${files[@]}" SHA256SUMS.txt --repo "$repo" \
  --verify-tag --draft --title "LlamaBay $TAG" --notes-file ../release_notes.md
gh release view "$TAG" --repo "$repo" --json isDraft,assets,url |
  jq -er 'select(.isDraft and (.assets | length == 4) and all(.assets[]; .state == "uploaded")) | .url'
