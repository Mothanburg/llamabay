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
changes=$(awk -v version="[${TAG#v}]" '
  $1 == "##" && found { exit }
  $1 == "##" && $2 == version { found=1; next }
  found { print }
' ../CHANGELOG.md)
[[ -n $changes ]] || { echo "Missing changelog entry for $TAG" >&2; exit 1; }

cat > ../release_notes.md <<EOF
## LlamaBay $TAG
$changes

### Installation

Install [llama.cpp](https://github.com/ggml-org/llama.cpp/releases) separately. See the [quick start](https://github.com/$repo/blob/$TAG/README.md#quick-start) or [中文指南](https://github.com/$repo/blob/$TAG/README.zh-CN.md#快速启动).

| Platform | Archive |
| --- | --- |
| Windows x64 | \`${files[1]}\` |
| macOS 13+ on Apple Silicon | \`${files[0]}\` |
| Linux x64 | \`${files[2]}\` |

### Verification

The binaries are unsigned and the macOS app has no notarization. Download \`SHA256SUMS.txt\` from this release and compare the digest for your file before opening it.

- Windows PowerShell — \`Get-FileHash ${files[1]} -Algorithm SHA256\`
- macOS — \`shasum -a 256 ${files[0]}\`
- Linux — \`sha256sum ${files[2]}\`
EOF
gh release create "$TAG" "${files[@]}" SHA256SUMS.txt --repo "$repo" \
  --verify-tag --draft --title "LlamaBay $TAG" --notes-file ../release_notes.md
id=$(gh release view "$TAG" --repo "$repo" --json databaseId --jq .databaseId)
gh api "repos/$repo/releases/$id" > ../draft.json
jq -er --arg tag "$TAG" '
  select(.draft and .tag_name == $tag and (.assets | length == 4)
         and all(.assets[]; .state == "uploaded")) | .html_url
' ../draft.json
# Compare our own fixed list of filenames with the digests GitHub stored.
for asset in "${files[@]}" SHA256SUMS.txt; do
  digest=$(sha256sum "$asset" | cut -d" " -f1)
  jq -e --arg name "$asset" --arg digest "sha256:$digest" \
    'any(.assets[]; .name == $name and .digest == $digest)' ../draft.json >/dev/null
  echo "$digest  $asset"
done
