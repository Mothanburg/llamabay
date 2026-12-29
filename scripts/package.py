"""Build a minimal archive from the native release binary."""

import argparse
import plistlib
import tarfile
import tempfile
import zipfile
from pathlib import Path

from targets import ROOT, filename, native, version

LICENSES = {"LICENSE-MIT", "LICENSE-APACHE", "THIRD_PARTY_LICENSES.md"}
CONTENTS = "LlamaBay.app/Contents"
EXECUTABLES = {"linux": "llamabay", "windows": "llamabay.exe", "macos": CONTENTS + "/MacOS/llamabay"}


def resources(system):
    files = {name: ROOT / name for name in LICENSES}
    if system == "linux":
        files["llamabay.desktop"] = ROOT / "packaging/linux/llamabay.desktop"
        files["llamabay.svg"] = ROOT / "packaging/llamabay.svg"
    elif system == "macos":
        files[CONTENTS + "/Resources/llamabay.icns"] = ROOT / "packaging/llamabay.icns"
    return files


def bundle(version):
    return {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleIconFile": "llamabay.icns",
        "CFBundleDisplayName": "LlamaBay",
        "CFBundleExecutable": "llamabay",
        "CFBundleIdentifier": "io.github.Mothanburg.llamabay",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "LlamaBay",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "LSMinimumSystemVersion": "13.0",
        "NSHighResolutionCapable": True,
    }


def package(row, tag, output):
    if tag not in ("v" + version(), "v" + version() + "-dryrun"):
        raise ValueError("Tag does not match Cargo.toml")
    system = row["os"]
    archive = output / filename(row, tag)
    root = archive.name[:-len(row["archive"]) - 1]
    output.mkdir(parents=True, exist_ok=True)
    directory = ROOT / "target"
    if system == "linux":
        directory = directory / "focal" / row["target"]
    exe = EXECUTABLES[system]
    files = resources(system)
    files[exe] = directory / "release" / Path(exe).name
    with tempfile.TemporaryDirectory() as tmp:
        if system == "macos":
            plist = Path(tmp) / "Info.plist"
            plist.write_bytes(plistlib.dumps(bundle(version())))
            files[CONTENTS + "/Info.plist"] = plist
        if system == "windows":
            with zipfile.ZipFile(archive, "x", zipfile.ZIP_DEFLATED) as out:
                for name, path in sorted(files.items()):
                    out.write(path, root + "/" + name)
        else:
            with tarfile.open(archive, "x:gz") as out:
                for name, path in sorted(files.items()):
                    out.add(path, root + "/" + name, recursive=False)
    return archive


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("target")
    parser.add_argument("tag")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    print(package(native(args.target), args.tag, args.output))
