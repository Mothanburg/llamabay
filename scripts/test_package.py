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
