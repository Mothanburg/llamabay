import re
import unittest
from targets import ROOT, filename, release_tag, targets, validate, version


class TargetTests(unittest.TestCase):
    def test_native_matrix(self):
        self.assertEqual({k: v["runner"] for k, v in targets().items()}, {
            "x86_64-pc-windows-msvc": "windows-2025",
            "aarch64-pc-windows-msvc": "windows-11-arm",
            "x86_64-unknown-linux-gnu": "ubuntu-24.04",
            "aarch64-unknown-linux-gnu": "ubuntu-24.04-arm",
            "aarch64-apple-darwin": "macos-26",
            "x86_64-apple-darwin": "macos-26-intel",
        })

    def test_rejects_invalid_matrix(self):
        rows = list(targets().values())
        for invalid in [rows[1:], rows + rows[:1]]:
            with self.assertRaises(ValueError):
                validate(invalid)
        for key, value in dict(target="../other", runner="windows-11-arm", os="linux",
                               arch="aarch64", archive="tar.gz", display_name="bad\nname").items():
            with self.subTest(key=key), self.assertRaises(ValueError):
                validate([dict(rows[0], **{key: value})] + rows[1:])

    def test_download_guides(self):
        expected = [(r["display_name"], r["minimum_version"],
                     r["target"] + "." + r["archive"]) for r in targets().values()]
        for path in ("README.md", "README.zh-CN.md"):
            with self.subTest(path=path):
                text = (ROOT / path).read_text(encoding="utf-8")
                self.assertIn("https://github.com/Mothanburg/llamabay/releases/latest)", text)
                self.assertNotRegex(text, r"llamabay/releases/(?:download|tag)/v|llamabay-v\d+\.\d+\.\d+")
                rows = re.findall(
                    r"^\| ([^|]+) \| [^|]+ \| ([^|]+) \| `([^`]+\.(?:zip|tar\.gz))` \|$",
                    text, re.M)
                self.assertCountEqual(rows, expected)

    def test_tags(self):
        tag = "v" + version()
        self.assertEqual(release_tag("push", "refs/tags/" + tag, ""), tag)
        for event, ref in [("workflow_dispatch", "refs/tags/" + tag),
                           ("push", "refs/heads/release-check/test")]:
            self.assertEqual(release_tag(event, ref, "true"), tag + "-dryrun")
        for event, ref in [("workflow_dispatch", "refs/heads/main"),
                           ("push", "refs/tags/v999.0.0"), ("push", "refs/heads/main")]:
            with self.assertRaises(ValueError):
                release_tag(event, ref, "false")
        for row in targets().values():
            self.assertEqual(filename(row, tag + "-dryrun"),
                             filename(row, tag).replace(tag, tag + "-dryrun"))
