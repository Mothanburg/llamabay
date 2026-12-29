"""Collect per-target artifacts without merging duplicate files, then verify digests."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
from pathlib import Path

from targets import filename, targets, validate, version

SUMS = "SHA256SUMS.txt"
LEGACY = {
    "x86_64-pc-windows-msvc": ("Windows x64", "zip"),
    "x86_64-unknown-linux-gnu": ("Linux x64", "tar.gz"),
    "aarch64-apple-darwin": ("macOS Apple Silicon", "tar.gz"),
}


def digest(path):
    hasher = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def collect(rows, tag, artifacts, dist, recovery):
    expected = {"release-" + row["target"]: filename(row, tag) for row in rows.values()}
    if recovery:
        expected["release-checksums"] = SUMS
    if {p.name for p in artifacts.iterdir()} != expected.keys():
        raise ValueError(f"Expected artifact directories {sorted(expected)}")
    dist.mkdir()
    for folder, name in expected.items():
        source = artifacts / folder
        path = source / name
        if (source.is_symlink() or not source.is_dir() or list(source.iterdir()) != [path]
                or path.is_symlink() or not path.is_file() or not path.stat().st_size):
            raise ValueError(f"Expected only {name} in {folder}")
        shutil.copyfile(path, dist / name)
    archives = sorted(filename(row, tag) for row in rows.values())
    sums = "".join(f"{digest(dist / name)}  {name}\n" for name in archives).encode()
    if recovery:
        if (dist / SUMS).read_bytes() != sums:
            raise ValueError("Checksum mismatch")
    else:
        (dist / SUMS).write_bytes(sums)
    print(sums.decode(), end="")
    return archives + [SUMS]


def output(*args):
    return subprocess.check_output(args, text=True, encoding="utf-8").strip()


def release_inputs(sha, tag):
    def read(path):
        return output("git", "show", sha + ":" + path)

    if tag != "v" + version(read("Cargo.toml")):
        raise ValueError("Tag does not match the original workspace version")
    path = "packaging/targets.json"
    if output("git", "ls-tree", "--name-only", sha, "--", path):
        rows = validate(json.loads(read(path)), current=False)
    elif tag in ("v0.1.0", "v0.1.1"):
        rows = {name: dict(target=name, display_name=label, archive=ext)
                for name, (label, ext) in LEGACY.items()}
    else:
        raise ValueError("Missing original target manifest")
    return rows, read("CHANGELOG.md")


def notes(repo, tag, rows, changelog):
    sections = re.split(r"^## ", changelog, flags=re.M)
    changes, = [s.partition("\n")[2].strip() for s in sections if s.startswith(f"[{tag[1:]}]")]
    if not changes:
        raise ValueError("Missing changelog entry")
    url = f"https://github.com/{repo}"
    lines = [
        f"## LlamaBay {tag}", "", changes, "", "### Installation", "",
        "Install [llama.cpp](https://github.com/ggml-org/llama.cpp/releases) separately. "
        f"See the [quick start]({url}/blob/{tag}/README.md#quick-start) or "
        f"[中文指南]({url}/blob/{tag}/README.zh-CN.md#快速启动).", "",
        "| Platform | Minimum target | Download | Verify locally |", "| --- | --- | --- | --- |",
    ]
    for target, row in sorted(rows.items()):
        name = filename(row, tag)
        if "windows" in target:
            command = f"Get-FileHash {name} -Algorithm SHA256"
        elif "darwin" in target:
            command = f"shasum -a 256 {name}"
        else:
            command = f"sha256sum {name}"
        lines.append(f"| {row['display_name']} | {row.get('minimum_version', 'See README')} | "
                     f"[{name}]({url}/releases/download/{tag}/{name}) | `{command}` |")
    lines.extend(["", "### Verification", "",
                  f"Compare each digest with [`{SUMS}`]({url}/releases/download/{tag}/{SUMS}) "
                  "before opening the app. "
                  "There is no publisher signing or macOS notarization."])
    return "\n".join(lines) + "\n"


def verify_upload(data, tag, dist, names):
    if (data["draft"] is not True or data["tag_name"] != tag
            or sorted(a["name"] for a in data["assets"]) != sorted(names)):
        raise ValueError("Unexpected draft or asset set")
    for asset in data["assets"]:
        name = asset["name"]
        if asset["state"] != "uploaded" or asset["digest"] != "sha256:" + digest(dist / name):
            raise ValueError(f"Upload verification failed for {name}")
    print(data["html_url"])


def draft(create):
    tag, run_id, repo = (os.environ[k] for k in ("TAG", "SOURCE_RUN", "GITHUB_REPOSITORY"))
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag) or not re.fullmatch("[0-9]+", run_id):
        raise ValueError("Invalid release tag or run ID")
    api = "repos/" + repo + "/"
    sha = output("gh", "api", api + "commits/" + tag, "--jq", ".sha")
    run = json.loads(output("gh", "api", api + "actions/runs/" + run_id))
    if (not re.fullmatch("[a-f0-9]{40}", sha)
            or run["path"] != ".github/workflows/release.yml" or run["event"] != "push"
            or run["head_repository"]["full_name"] != repo or run["repository"]["full_name"] != repo
            or run["head_branch"] != tag or run["head_sha"] != sha or str(run["id"]) != run_id):
        raise ValueError("Source run does not match the release tag")
    rows, changelog = release_inputs(sha, tag)
    existing = output("gh", "api", "--paginate", api + "releases?per_page=100", "--jq", ".[].tag_name")
    if tag in existing.splitlines():
        raise ValueError("Release or draft already exists")
    if not create:
        return
    dist = Path("dist")
    names = collect(rows, tag, Path("artifacts"), dist, True)
    path = dist / "release_notes.md"
    path.write_text(notes(repo, tag, rows, changelog), encoding="utf-8")
    subprocess.run(["gh", "release", "create", tag, *(dist / name for name in names),
                    "--repo", repo, "--verify-tag", "--draft", "--title", "LlamaBay " + tag,
                    "--notes-file", path], check=True)
    release_id = output("gh", "release", "view", tag, "--repo", repo,
                        "--json", "databaseId", "--jq", ".databaseId")
    data = json.loads(output("gh", "api", api + "releases/" + release_id))
    verify_upload(data, tag, dist, names)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=["verify", "create", "checksums"])
    args = parser.parse_args()
    if args.command == "checksums":
        collect(targets(), os.environ["TAG"], Path("artifacts"), Path("dist"), False)
    else:
        draft(args.command == "create")
