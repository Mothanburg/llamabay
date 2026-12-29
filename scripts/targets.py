"""Native build matrix and asset names. Python 3.8+, including Ubuntu 20.04."""

import argparse
import json
import os
import platform
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SYSTEMS = {"Linux": "linux", "Windows": "windows", "Darwin": "macos"}
SUFFIXES = {"linux": "unknown-linux-gnu", "windows": "pc-windows-msvc", "macos": "apple-darwin"}
ARCHES = {"x86_64": "X64", "aarch64": "ARM64"}
FIELDS = {"target", "runner", "os", "arch", "archive", "display_name", "minimum_version"}


def validate(rows, current=True):
    if not isinstance(rows, list) or not rows:
        raise ValueError("Empty target manifest")
    result = {}
    for row in rows:
        if set(row) != FIELDS or not all(isinstance(v, str) and re.fullmatch(
                r"[A-Za-z0-9][A-Za-z0-9 ._-]*", v) for v in row.values()):
            raise ValueError(f"Malformed target: {row}")
        system, arch, name = row["os"], row["arch"], row["target"]
        if (system not in SUFFIXES or arch not in ARCHES or name in result
                or name != f"{arch}-{SUFFIXES[system]}"
                or row["archive"] != ("zip" if system == "windows" else "tar.gz")):
            raise ValueError(f"Invalid or duplicate target: {name}")
        runner = row["runner"]
        prefix = {"linux": "ubuntu-", "windows": "windows-", "macos": "macos-"}[system]
        arm = not runner.endswith("-intel") if system == "macos" else runner.endswith("-arm")
        if not runner.startswith(prefix) or arm != (arch == "aarch64"):
            raise ValueError(f"Runner mismatch for {name}: {runner}")
        result[name] = row
    if current and set(result) != {f"{a}-{s}" for a in ARCHES for s in SUFFIXES.values()}:
        raise ValueError("All six native targets are required")
    return result


def targets():
    return validate(json.loads((ROOT / "packaging/targets.json").read_text(encoding="utf-8")))


def version(cargo=None):
    if cargo is None:
        cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    section = cargo.split("[workspace.package]", 1)[1].split("\n[", 1)[0]
    match = re.search(r'^version\s*=\s*"(\d+\.\d+\.\d+)"\s*$', section, re.M)
    if not match:
        raise ValueError("Invalid workspace version")
    return match[1]


def filename(row, tag):
    if not re.fullmatch(r"v\d+\.\d+\.\d+(-dryrun)?", tag):
        raise ValueError(f"Invalid release tag: {tag}")
    return f"llamabay-{tag}-{row['target']}.{row['archive']}"


def native(target=None, rust=True):
    machine = platform.machine().lower()
    if platform.system() == "Windows":
        machine = os.environ.get("PROCESSOR_ARCHITEW6432", os.environ.get(
            "PROCESSOR_ARCHITECTURE", machine)).lower()
    arch = {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    system = SYSTEMS[platform.system()]
    host = f"{arch}-{SUFFIXES[system]}"
    runner = os.environ.get("RUNNER_ARCH", ARCHES[arch])
    print(f"System {platform.platform()}, CPU {machine}, runner {runner}, target {target or host}",
          file=sys.stderr)
    if (target and target != host) or runner != ARCHES[arch]:
        raise ValueError(f"Expected native host {host}, got {target} on {runner}")
    if system == "macos" and subprocess.run(
            ["sysctl", "-in", "sysctl.proc_translated"], capture_output=True).stdout.strip() == b"1":
        raise ValueError("Rosetta translation detected")
    if rust:
        info = subprocess.check_output(["rustc", "-vV"], text=True)
        print(info, subprocess.check_output(["cargo", "-V"], text=True), file=sys.stderr)
        if "host: " + host not in info.splitlines():
            raise ValueError(f"Expected Rust host {host}")
    return targets()[host]


def release_tag(event, ref, dry_run):
    expected = "v" + version()
    if event == "push" and ref == "refs/tags/" + expected:
        return expected
    if ((event == "workflow_dispatch" and dry_run == "true")
            or (event == "push" and ref.startswith("refs/heads/release-check/"))):
        return expected + "-dryrun"
    raise ValueError(f"Expected tag {expected}, release-check branch or manual dry run")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=["matrix", "release", "native", "version"])
    parser.add_argument("target", nargs="?")
    args = parser.parse_args()
    if args.command == "native":
        print(native(args.target)["target"])
    elif args.command == "version":
        print(version())
    else:
        rows = list(targets().values())
        if args.command == "release":
            tag = release_tag(os.environ["GITHUB_EVENT_NAME"], os.environ["GITHUB_REF"],
                              os.environ.get("DRY_RUN"))
            print("tag=" + tag)
            for row in rows:
                row["file"] = filename(row, tag)
        print("matrix=" + json.dumps({"include": rows}, separators=(",", ":")))
