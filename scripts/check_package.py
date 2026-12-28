"""Exercise a freshly packed native release on its own runner (Python 3.8+)."""

import platform
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


def check_glibc(versions):
    required = re.findall(r"\bGLIBC_(\d+(?:\.\d+)+)\b", versions)
    if not required:
        raise ValueError("No glibc version requirements found")
    highest = max(tuple(map(int, value.split("."))) for value in required)
    if highest > (2, 31):
        raise ValueError(f"Requires glibc {'.'.join(map(str, highest))}, above 2.31")
    return ".".join(map(str, highest))


LICENSES = {"LICENSE-MIT", "LICENSE-APACHE", "THIRD_PARTY_LICENSES.md"}
EXECUTABLES = {
    "Linux": "llamabay",
    "Darwin": "LlamaBay.app/Contents/MacOS/llamabay",
    "Windows": "llamabay.exe",
}


def check_contents(root, system):
    expected = LICENSES | {EXECUTABLES[system]}
    if system == "Linux":
        expected.update({"llamabay.desktop", "llamabay.svg"})
    elif system == "Darwin":
        expected.update({"LlamaBay.app/Contents/Info.plist",
                         "LlamaBay.app/Contents/Resources/llamabay.icns"})

    paths = {root / name for name in expected}
    for entry in root.rglob("*"):
        if entry not in paths and not any(entry in path.parents for path in paths):
            raise ValueError(f"Unexpected package entry: {entry.relative_to(root)}")
    for path in paths:
        if not path.is_file() or not path.stat().st_size:
            raise ValueError(f"Missing or empty file: {path.relative_to(root)}")
    return root / EXECUTABLES[system]


def check_package(archive, version, directory):
    shutil.unpack_archive(archive, directory)
    root, = directory.iterdir()
    system = platform.system()
    exe = check_contents(root, system)
    if system == "Linux":
        versions = subprocess.check_output(["readelf", "-V", exe], text=True)
        print("Highest glibc requirement:", check_glibc(versions))
    elif system == "Darwin":
        subprocess.run(["plutil", "-lint", exe.parent.parent / "Info.plist"], check=True)

    for flag, expected in [("--version", f"llamabay {version}"), ("--help", "--preset")]:
        result = subprocess.run([exe, flag], cwd=directory, capture_output=True, text=True,
                                check=True, timeout=30, encoding="utf-8")
        valid = result.stdout.strip() == expected if flag == "--version" else expected in result.stdout
        if not valid:
            raise ValueError(f"{flag} returned {result.stdout!r} {result.stderr!r}")
        print(exe.name, flag, "OK")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        check_package(sys.argv[1], sys.argv[2], Path(temp))
