"""Validate a native release before it can enter the checksum set (Python 3.8+)."""

import argparse
import os
import plistlib
import re
import shutil
import stat
import struct
import subprocess
import tarfile
import tempfile
import zipfile
from pathlib import Path

from package import CONTENTS, EXECUTABLES, bundle, resources
from targets import ROOT, SYSTEMS, filename, native, version


def check_glibc(versions):
    required = re.findall(r"\bGLIBC_(\d+(?:\.\d+)+)\b", versions)
    if not required:
        raise ValueError("No glibc version requirements found")
    highest = max(tuple(map(int, value.split("."))) for value in required)
    if highest > (2, 31):
        raise ValueError(f"Requires glibc {'.'.join(map(str, highest))}, above 2.31")
    return ".".join(map(str, highest))


def expected_files(system):
    names = set(resources(system)) | {EXECUTABLES[system]}
    if system == "macos":
        names.add(CONTENTS + "/Info.plist")
    return names


def check_contents(root, system):
    system = SYSTEMS.get(system, system)
    paths = {root / name for name in expected_files(system)}
    for entry in root.rglob("*"):
        if entry.is_symlink() or (entry not in paths and not any(entry in p.parents for p in paths)):
            raise ValueError(f"Unexpected package entry: {entry.relative_to(root)}")
    for path in paths:
        if not path.is_file() or not path.stat().st_size:
            raise ValueError(f"Missing or empty file: {path.relative_to(root)}")
    return root / EXECUTABLES[system]


def extract(archive, row, directory):
    tag = "v" + version()
    if archive.name not in (filename(row, tag), filename(row, tag + "-dryrun")):
        raise ValueError(f"Unexpected filename: {archive.name}")
    root = archive.name[:-len(row["archive"]) - 1]
    expected = {root + "/" + name for name in expected_files(row["os"])}
    zipped = row["archive"] == "zip"
    seen = set()
    files = {}
    # Match raw names before touching disk. Never ask an archive to choose a destination.
    with (zipfile.ZipFile(archive) if zipped else tarfile.open(archive, "r:gz")) as src:
        for entry in src.infolist() if zipped else src:
            if zipped:
                name, mode, size = entry.orig_filename, entry.external_attr >> 16, entry.file_size
                folder = entry.is_dir()
                valid = stat.S_IFMT(mode) in (0, stat.S_IFDIR if folder else stat.S_IFREG)
                if folder:
                    name = name[:-1]
            else:
                name, mode, size = entry.name, entry.mode, entry.size
                folder = entry.isdir()
                valid = folder or entry.type in (tarfile.REGTYPE, tarfile.AREGTYPE)
            allowed = any(p.startswith(name + "/") for p in expected) if folder else name in expected
            if not valid or not allowed or name in seen or (not folder and not size):
                raise ValueError(f"Unsafe, duplicate, empty or unexpected entry: {name!r}")
            seen.add(name)
            if not folder:
                files[name] = entry, mode
        if files.keys() != expected:
            raise ValueError(f"Missing files: {expected - files.keys()}")
        for name, (entry, mode) in files.items():
            path = directory / name
            path.parent.mkdir(parents=True, exist_ok=True)
            with (src.open(entry) if zipped else src.extractfile(entry)) as data, path.open("xb") as dest:
                shutil.copyfileobj(data, dest)
            if not zipped:
                path.chmod(mode & 0o777)
    return directory / root


def check_header(data, system, arch):
    arm = arch == "aarch64"
    if system == "linux":
        valid = (len(data) >= 64 and data[:7] == b"\x7fELF\x02\x01\x01"
                 and struct.unpack_from("<H", data, 18)[0] == (183 if arm else 62))
    elif system == "windows":
        offset = int.from_bytes(data[60:64], "little")
        valid = (data[:2] == b"MZ" and offset >= 64 and len(data) >= offset + 24 + 112
                 and data[offset:offset + 4] == b"PE\0\0"
                 and struct.unpack_from("<H", data, offset + 4)[0] == (0xaa64 if arm else 0x8664)
                 and struct.unpack_from("<H", data, offset + 24)[0] == 0x20b
                 and struct.unpack_from("<H", data, offset + 24 + 68)[0] == 2)
    else:
        valid = (len(data) >= 32 and data[:4] == b"\xcf\xfa\xed\xfe"
                 and struct.unpack_from("<I", data, 4)[0] == (0x100000c if arm else 0x1000007))
    if not valid:
        raise ValueError(f"Invalid {system} {arch} executable header or subsystem")
    print("Verified", system, arch)


def inspect_linux(exe, arch):
    output = subprocess.check_output(["readelf", "-h", "-W", "-l", "-V", exe], text=True)
    loader = "/lib/ld-linux-aarch64.so.1" if arch == "aarch64" else "/lib64/ld-linux-x86-64.so.2"
    machine = "AArch64" if arch == "aarch64" else "Advanced Micro Devices X86-64"
    if not all(s in output for s in ("ELF64", machine, "Requesting program interpreter: " + loader + "]")):
        raise ValueError("Wrong ELF machine or interpreter")
    print("Highest glibc requirement:", check_glibc(output))
    libs = subprocess.check_output(["ldd", exe], text=True)
    print(libs)
    if "not found" in libs:
        raise ValueError("Missing shared library")


def inspect_macos(exe, expected_version):
    plist = exe.parent.parent / "Info.plist"
    subprocess.run(["plutil", "-lint", plist], check=True)
    if plistlib.loads(plist.read_bytes()) != bundle(expected_version):
        raise ValueError("Incorrect app metadata")
    loads = subprocess.check_output(["otool", "-l", exe], text=True)
    if not re.search(r"^\s*minos 13\.0(?:\.0)?\s*$", loads, re.M):
        raise ValueError("Expected macOS deployment target 13.0")
    libs = subprocess.check_output(["otool", "-L", exe], text=True).splitlines()[1:]
    print(*libs, sep="\n")
    if (not libs or any(not line.strip().startswith(("/System/Library/", "/usr/lib/")) for line in libs)
            or re.search(r"^\s*path /(?!usr/lib/|System/Library/)", loads, re.M)):
        raise ValueError("Non-system macOS dependency or search path")


def inspect_icon(exe):
    import ctypes
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.LoadLibraryExW.restype = ctypes.c_void_p
    module = kernel.LoadLibraryExW(str(exe), None, 2)  # LOAD_LIBRARY_AS_DATAFILE
    if not module:
        raise ctypes.WinError(ctypes.get_last_error())
    handle = ctypes.c_void_p(module)
    try:
        if not kernel.FindResourceW(handle, 1, 14):  # RT_GROUP_ICON
            raise ValueError("Missing application icon")
        icon = (ROOT / "packaging/llamabay.ico").read_bytes()
        size, offset = struct.unpack_from("<II", icon, 14)
        if icon[offset:offset + size] not in exe.read_bytes():
            raise ValueError("Wrong application icon")
    finally:
        kernel.FreeLibrary(handle)


def check_package(archive, expected_version, target, directory):
    row = native(target, rust=False)
    if expected_version != version():
        raise ValueError("Version mismatch with Cargo.toml")
    system, arch = row["os"], row["arch"]
    root = extract(archive, row, directory)
    exe = check_contents(root, system)
    for name, original in resources(system).items():
        if (root / name).read_bytes() != original.read_bytes():
            raise ValueError(f"Modified resource: {name}")
    with exe.open("rb") as binary:
        check_header(binary.read(65536), system, arch)
    if system != "windows" and not exe.stat().st_mode & stat.S_IXUSR:
        raise ValueError("Missing executable permission")
    if system == "linux":
        inspect_linux(exe, arch)
    elif system == "macos":
        inspect_macos(exe, expected_version)
    else:
        inspect_icon(exe)
    for flag, expected in [("--version", f"llamabay {expected_version}"), ("--help", "--preset")]:
        result = subprocess.run([exe, flag], cwd=directory, capture_output=True, text=True,
                                check=True, timeout=30, encoding="utf-8")
        valid = result.stdout.strip() == expected if flag == "--version" else expected in result.stdout
        if not valid:
            raise ValueError(f"{flag} returned {result.stdout!r} {result.stderr!r}")
        print(exe.name, flag, "OK")
    if system == "linux":
        env = dict(os.environ, DISPLAY="", WAYLAND_DISPLAY="")
        result = subprocess.run([exe, "--state-dir", directory / "state"], env=env, cwd=directory,
                                capture_output=True, timeout=30)
        if result.returncode != 1 or b"no graphical display" not in result.stderr:
            raise ValueError(f"Unexpected headless exit: {result}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("archive", type=Path)
    parser.add_argument("version")
    parser.add_argument("target")
    args = parser.parse_args()
    os.environ["LC_ALL"] = "C"
    with tempfile.TemporaryDirectory(prefix="LlamaBay 中文 ") as tmp:
        check_package(args.archive, args.version, args.target, Path(tmp))
