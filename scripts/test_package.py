import io
import plistlib
import struct
import tarfile
import zipfile
from unittest.mock import patch

from package import bundle
from targets import filename, targets, version
from check_package import check_header, extract, inspect_macos
import tempfile
import unittest
from pathlib import Path

from check_package import check_contents, check_glibc


class GlibcTests(unittest.TestCase):
    def test_accepts_focal(self):
        self.assertEqual(check_glibc("GLIBC_2.31 GLIBC_2.9 GLIBC_2.2.5"), "2.31")

    def test_rejects_newer_or_missing_requirements(self):
        for value in ("GLIBC_2.32", "GLIBC_2.31 GLIBC_2.43", "", "GLIBC_PRIVATE"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                check_glibc(value)


class PackageTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for name in ("LICENSE-MIT", "LICENSE-APACHE", "THIRD_PARTY_LICENSES.md"):
            (self.root / name).write_text("license")

    def test_windows_excludes_repository_files(self):
        exe = self.root / "llamabay.exe"
        exe.write_bytes(b"exe")
        self.assertEqual(check_contents(self.root, "Windows"), exe)
        (self.root / "docs").mkdir()
        with self.assertRaisesRegex(ValueError, "Unexpected.*docs"):
            check_contents(self.root, "Windows")

    def test_linux_requires_icon_and_licenses(self):
        for name in ("llamabay", "llamabay.desktop", "llamabay.svg"):
            (self.root / name).write_bytes(b"data")
        self.assertEqual(check_contents(self.root, "Linux"), self.root / "llamabay")
        for name in ("llamabay.svg", "THIRD_PARTY_LICENSES.md"):
            with self.subTest(name=name):
                (self.root / name).write_bytes(b"")
                with self.assertRaisesRegex(ValueError, name):
                    check_contents(self.root, "Linux")
                (self.root / name).write_bytes(b"data")

    def test_macos_checks_bundle_contents(self):
        app = self.root / "LlamaBay.app/Contents"
        for name in ("MacOS/llamabay", "Resources/llamabay.icns", "Info.plist"):
            (app / name).parent.mkdir(parents=True, exist_ok=True)
            (app / name).write_bytes(b"data")
        self.assertEqual(check_contents(self.root, "Darwin"), app / "MacOS/llamabay")
        (app / "Resources/README.md").write_text("extra")
        with self.assertRaisesRegex(ValueError, "Unexpected.*README"):
            check_contents(self.root, "Darwin")


class HeaderTests(unittest.TestCase):
    def test_architecture_and_truncation(self):
        for arch, elf, pe, mach in [("aarch64", 183, 0xaa64, 0x100000c),
                                    ("x86_64", 62, 0x8664, 0x1000007)]:
            linux = b"\x7fELF\x02\x01\x01".ljust(18, b"\0") + struct.pack("<H", elf) + bytes(44)
            macos = struct.pack("<II", 0xfeedfacf, mach) + bytes(24)
            windows = bytearray(256)
            windows[:2] = b"MZ"
            struct.pack_into("<I4sH", windows, 60, 64, b"PE\0\0", pe)
            struct.pack_into("<H", windows, 88, 0x20b)
            struct.pack_into("<H", windows, 156, 2)
            for system, data in [("linux", linux), ("windows", windows), ("macos", macos)]:
                with self.subTest(system=system, arch=arch):
                    check_header(data, system, arch)
                    other = "x86_64" if arch == "aarch64" else "aarch64"
                    with self.assertRaises(ValueError):
                        check_header(data, system, other)
                    for bad in [data[:16], bytes(len(data))]:
                        with self.assertRaises(ValueError):
                            check_header(bad, system, arch)
            windows[156] = 3
            with self.assertRaises(ValueError):
                check_header(windows, "windows", arch)

    @patch("check_package.subprocess.run")
    @patch("check_package.subprocess.check_output")
    def test_macos_versions(self, output, run):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            exe = root / "MacOS/llamabay"
            for key in ("CFBundleShortVersionString", "CFBundleVersion", "LSMinimumSystemVersion"):
                meta = bundle(version())
                meta[key] = "99.0"
                (root / "Info.plist").write_bytes(plistlib.dumps(meta))
                with self.assertRaisesRegex(ValueError, "metadata"):
                    inspect_macos(exe, version())
            (root / "Info.plist").write_bytes(plistlib.dumps(bundle(version())))
            output.return_value = "minos 14.0"
            with self.assertRaisesRegex(ValueError, "deployment"):
                inspect_macos(exe, version())


class ExtractionTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name)

    def test_tar_rejected_before_extraction(self):
        row = targets()["x86_64-unknown-linux-gnu"]
        archive = self.path / filename(row, "v" + version())
        root = archive.name[:-7]
        for name, kind in [("wrong/file", b"0"), ("../outside", b"0"), ("/absolute", b"0"),
                           (root + "/llamabay", b"2"), (root + "/llamabay", b"1"),
                           (root + "/llamabay", b"6"), (root + "/LICENSE-MIT", b"0")]:
            with tarfile.open(archive, "w:gz") as out:
                for entry, ty in [(root + "/LICENSE-MIT", b"0"), (name, kind)]:
                    info = tarfile.TarInfo(entry)
                    info.size = 1
                    info.type = ty
                    out.addfile(info, io.BytesIO(b"x"))
            with self.subTest(name=name, kind=kind), self.assertRaisesRegex(ValueError, "Unsafe"):
                extract(archive, row, self.path)
            self.assertFalse((self.path / root).exists())

    def test_zip_rejected_before_extraction(self):
        row = targets()["aarch64-pc-windows-msvc"]
        archive = self.path / filename(row, "v" + version())
        for name in ["../bad", "C:/bad", "wrong/root", archive.stem + "/llamabay.exe"]:
            with zipfile.ZipFile(archive, "w") as out:
                info = zipfile.ZipInfo(name)
                if name.endswith(".exe"):
                    info.external_attr = 0o120777 << 16
                out.writestr(info, b"bad")
            with self.assertRaisesRegex(ValueError, "Unsafe"):
                extract(archive, row, self.path)
        with self.assertRaisesRegex(ValueError, "filename"):
            extract(archive, targets()["x86_64-pc-windows-msvc"], self.path)

    def test_missing_license(self):
        row = targets()["aarch64-pc-windows-msvc"]
        archive = self.path / filename(row, "v" + version())
        with zipfile.ZipFile(archive, "w") as out:
            out.writestr(archive.stem + "/llamabay.exe", b"data")
        with self.assertRaisesRegex(ValueError, "LICENSE-MIT"):
            extract(archive, row, self.path)
