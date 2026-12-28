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


def check_package(archive, version, directory):
    shutil.unpack_archive(archive, directory)
    root, = directory.iterdir()
    for name in ("README.md", "README.zh-CN.md", "CHANGELOG.md", "LICENSE-MIT",
                 "LICENSE-APACHE", "SECURITY.md", "THIRD_PARTY_LICENSES.md",
                 "CONTRIBUTING.md", "CODE_OF_CONDUCT.md", "docs/RELEASING.md"):
        if not (root / name).is_file():
            raise ValueError(f"Missing {name}")
    for guide in ("README.md", "README.zh-CN.md"):
        for link in re.findall(r"\]\(([^)]+)\)", (root / guide).read_text(encoding="utf-8")):
            if "://" not in link and not link.startswith("#") and not (root / link.split("#")[0]).exists():
                raise ValueError(f"Broken package link: {link}")

    system = platform.system()
    exe = root / {"Linux": "llamabay", "Darwin": "LlamaBay.app/Contents/MacOS/llamabay",
                  "Windows": "llamabay.exe"}[system]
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
