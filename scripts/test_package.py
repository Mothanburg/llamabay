import unittest

from check_package import check_glibc


class GlibcTests(unittest.TestCase):
    def test_accepts_focal(self):
        self.assertEqual(check_glibc("GLIBC_2.31 GLIBC_2.9 GLIBC_2.2.5"), "2.31")

    def test_rejects_newer_or_missing_requirements(self):
        for value in ("GLIBC_2.32", "GLIBC_2.31 GLIBC_2.43", "", "GLIBC_PRIVATE"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                check_glibc(value)
