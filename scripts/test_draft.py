"""Exercise the release guards without contacting GitHub."""

import hashlib
import os
import subprocess
import tempfile
import unittest
from pathlib import Path


SCRIPT = Path(__file__).resolve().with_name("create-draft.sh")
MOCK = """#!/usr/bin/env bash
set -eu
case "$1 $2" in
  "api repos/example/app/commits/v0.1.1") echo verified ;;
  "api repos/example/app/actions/runs/12")
    printf '{"path":".github/workflows/release.yml","event":"push","head_repository":{"full_name":"example/app"},"head_branch":"v0.1.1","head_sha":"%s"}' "$SOURCE_SHA" ;;
  "release view")
    [[ -f created || -f ../created || -f existing || -f ../existing ]] || exit 1
    echo 23 ;;
  "api repos/example/app/releases/23")
    sha256sum llamabay-* SHA256SUMS.txt | jq -Rn '
      {draft:true,tag_name:"v0.1.1",html_url:"draft-url",assets:[
        inputs | split("  ") | {name:.[1],state:"uploaded",digest:("sha256:" + .[0])}
      ]}' ;;
  "release create") printf '%s\\n' "$@" > ../created ;;
  *) exit 2 ;;
esac
"""


class DraftTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        (self.root / "CHANGELOG.md").write_text("## [0.1.1] - 2026-12-28\nNew build\n## [0.1.0]\nOld build\n")
        gh = self.root / "gh"
        gh.write_text(MOCK)
        gh.chmod(0o755)
        dist = self.root / "dist"
        dist.mkdir()
        with (dist / "SHA256SUMS.txt").open("w") as manifest:
            for suffix in ("aarch64-apple-darwin.tar.gz", "x86_64-pc-windows-msvc.zip",
                           "x86_64-unknown-linux-gnu.tar.gz"):
                f = dist / ("llamabay-v0.1.1-" + suffix)
                f.write_text(suffix)
                print(hashlib.sha256(f.read_bytes()).hexdigest(), f.name, sep="  ", file=manifest)

    def create(self, sha="verified"):
        env = dict(PATH=str(self.root) + os.pathsep + os.environ["PATH"],
                   GITHUB_REPOSITORY="example/app", SOURCE_SHA=sha, TAG="v0.1.1", SOURCE_RUN="12")
        return subprocess.run(["bash", SCRIPT, "create"], cwd=self.root, env=env,
                              text=True, capture_output=True)

    def test_creates_only_a_verified_draft(self):
        result = self.create()
        self.assertEqual(result.returncode, 0, result.stderr)
        args = (self.root / "created").read_text().splitlines()
        self.assertIn("--draft", args)
        self.assertIn("--verify-tag", args)
        self.assertIn("SHA256SUMS.txt", args)

        notes = (self.root / "release_notes.md").read_text()
        self.assertIn("New build", notes)
        self.assertNotIn("Old build", notes)

    def test_rejects_mismatched_uploaded_digest(self):
        gh = self.root / "gh"
        gh.write_text(MOCK.replace("sha256:", "wrong:"))
        result = self.create()
        self.assertTrue((self.root / "created").exists())
        self.assertNotEqual(result.returncode, 0)

    def test_rejects_unrelated_run(self):
        self.assertNotEqual(self.create(sha="other").returncode, 0)
        self.assertFalse((self.root / "created").exists())

    def test_rejects_modified_archive(self):
        next((self.root / "dist").glob("*.zip")).write_text("changed")
        self.assertNotEqual(self.create().returncode, 0)
        self.assertFalse((self.root / "created").exists())

    def test_preserves_existing_release(self):
        (self.root / "existing").touch()
        self.assertNotEqual(self.create().returncode, 0)
        self.assertFalse((self.root / "created").exists())
