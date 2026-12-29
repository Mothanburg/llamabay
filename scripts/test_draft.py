"""Exercise the real draft entry point against local tag data and a fake gh."""
import json
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

from release import LEGACY, SUMS, collect, digest, notes
from targets import ROOT, filename, targets

SCRIPT = ROOT / "scripts/create-draft.sh"
MOCK = """#!/usr/bin/env python3
import json, os, sys, hashlib
from pathlib import Path
args = sys.argv[1:]
if args[:2] == ['release','create']:
    Path('created').write_text(json.dumps(args))
elif args[:2] == ['release','view']:
    print('23')
elif args[0] != 'api':
    sys.exit(2)
elif args[1] == '--paginate':
    if os.getenv('EXISTING'):
        print('v0.1.1')
elif args[1] == 'repos/example/app/commits/v0.1.1':
    print(os.environ['SHA'])
elif args[1] == 'repos/example/app/actions/runs/12':
    print(os.environ['RUN'])
elif args[1] == 'repos/example/app/releases/23':
    assets = [dict(name=p.name, state='uploaded',
        digest='sha256:' + hashlib.sha256(p.read_bytes()).hexdigest())
        for p in Path('dist').iterdir() if p.suffix != '.md']
    if os.getenv('WRONG'):
        assets[0]['digest']='bad'
    if os.getenv('DUPLICATE'):
        assets[-1]=assets[0]
    print(json.dumps(dict(draft=True,tag_name='v0.1.1',html_url='draft-url',assets=assets)))
else:
    sys.exit(2)
"""


class DraftTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        gh = self.root / "gh"
        gh.write_text(MOCK)
        gh.chmod(0o755)
        self.artifacts = self.root / "artifacts"
        self.rows = targets()
        self.changes = "## [0.1.1] - 2026-12-28\nNew build\n## [0.1.0]\nOld build\n"
        (self.root / "CHANGELOG.md").write_text(self.changes)
        (self.root / "Cargo.toml").write_text('[workspace.package]\nversion = "0.1.1"\n')
        (self.root / "packaging").mkdir()
        self.manifest = self.root / "packaging/targets.json"
        shutil.copyfile(ROOT / "packaging/targets.json", self.manifest)
        self.git("init", "-q")
        self.commit()
        self.prepare(self.rows)

    def git(self, *args):
        return subprocess.check_output(["git", "-c", "user.name=Test", "-c",
                                        "user.email=test@example.org", *args],
                                       cwd=self.root, text=True).strip()

    def commit(self):
        self.git("add", "Cargo.toml", "CHANGELOG.md", "packaging")
        self.git("commit", "-qm", "release snapshot")
        self.sha = self.git("rev-parse", "HEAD")
        self.run_data = dict(path=".github/workflows/release.yml", event="push", id=12,
                             repository=dict(full_name="example/app"),
                             head_repository=dict(full_name="example/app"),
                             head_branch="v0.1.1", head_sha=self.sha)

    def prepare(self, rows, tag="v0.1.1"):
        if self.artifacts.exists():
            shutil.rmtree(self.artifacts)
        lines = []
        for target, row in sorted(rows.items()):
            path = self.artifacts / ("release-" + target) / filename(row, tag)
            path.parent.mkdir(parents=True)
            path.write_text(target)
            lines.append(f"{digest(path)}  {path.name}\n")
        self.sums = self.artifacts / "release-checksums" / SUMS
        self.sums.parent.mkdir()
        self.sums.write_bytes("".join(lines).encode())

    def create(self, action="create", **options):
        env = dict(PATH=str(self.root) + os.pathsep + os.environ["PATH"],
                   GITHUB_REPOSITORY="example/app", SHA=self.sha, TAG="v0.1.1",
                   RUN=json.dumps(self.run_data), SOURCE_RUN="12")
        env.update(options)
        return subprocess.run(["bash", SCRIPT, action], cwd=self.root, env=env,
                              text=True, capture_output=True)

    def rejected(self, **options):
        self.assertNotEqual(self.create(**options).returncode, 0)
        self.assertFalse((self.root / "created").exists())

    def test_creates_only_a_verified_draft(self):
        self.manifest.write_text("unrelated checkout")
        self.assertEqual(self.create("verify").returncode, 0)
        result = self.create()
        self.assertEqual(result.returncode, 0, result.stderr)
        args = json.loads((self.root / "created").read_text())
        self.assertIn("--draft", args)
        self.assertIn("--verify-tag", args)
        self.assertIn("dist/" + SUMS, args)
        body = (self.root / "dist/release_notes.md").read_text()
        self.assertIn("New build", body)
        self.assertNotIn("Old build", body)
        for row in self.rows.values():
            self.assertIn(filename(row, "v0.1.1"), body)
        self.assertEqual(body, notes("example/app", "v0.1.1",
                                     dict(reversed(list(self.rows.items()))), self.changes))

    def test_release_links_are_pinned_to_the_tag(self):
        tag = "v2.3.4"
        changes = "## [Unreleased]\nFuture\n## [2.3.4]\nCurrent\n## [2.3.3]\nPast"
        body = notes("example/app", tag, self.rows, changes)
        self.assertIn("Current", body)
        self.assertNotIn("Past", body)
        self.assertNotIn("Future", body)
        base = f"https://github.com/example/app/releases/download/{tag}/"
        self.assertIn(f"]({base}{SUMS})", body)
        for row in self.rows.values():
            name = filename(row, tag)
            self.assertIn(f"[{name}]({base}{name})", body)
            self.assertIn(row["minimum_version"], body)
            command = {"windows": f"Get-FileHash {name} -Algorithm SHA256",
                       "linux": f"sha256sum {name}", "macos": f"shasum -a 256 {name}"}
            self.assertIn(f"`{command[row['os']]}`", body)

    def test_legacy_tag(self):
        self.manifest.unlink()
        self.commit()
        self.prepare({k: dict(target=k, archive=v[1]) for k, v in LEGACY.items()})
        result = self.create()
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_rejects_mismatched_uploaded_digest_or_duplicate(self):
        for key in ("WRONG", "DUPLICATE"):
            with self.subTest(key=key):
                result = self.create(**{key: "yes"})
                self.assertTrue((self.root / "created").is_file())
                self.assertNotEqual(result.returncode, 0)
                shutil.rmtree(self.root / "dist")

    def test_rejects_unrelated_run(self):
        for field in self.run_data:
            original = self.run_data[field]
            self.run_data[field] = dict(full_name="other/repo") if isinstance(original, dict) else "other"
            self.rejected()
            self.run_data[field] = original
        self.run_data["event"] = "workflow_dispatch"
        self.rejected()

    def test_rejects_wrong_version(self):
        (self.root / "Cargo.toml").write_text('[workspace.package]\nversion = "0.1.2"\n')
        self.commit()
        self.rejected()

    def test_rejects_modified_archive_or_checksum(self):
        next(self.artifacts.rglob("*.zip")).write_text("changed")
        self.rejected()
        shutil.rmtree(self.root / "dist")
        self.prepare(self.rows)
        self.sums.write_text("changed")
        self.rejected()

    def test_rejects_dry_run(self):
        self.prepare(self.rows, "v0.1.1-dryrun")
        self.rejected()

    def test_preserves_existing_release(self):
        for state in ("draft", "published"):
            self.rejected(EXISTING=state)

    def test_exact_artifacts_required(self):
        sums = self.sums.read_bytes()
        shutil.rmtree(self.sums.parent)
        dist = self.root / "dist"
        collect(self.rows, "v0.1.1", self.artifacts, dist, False)
        self.assertEqual((dist / SUMS).read_bytes(), sums)
        for folder in list(self.artifacts.iterdir()):
            missing = folder.rename(self.root / folder.name)
            with self.assertRaises(ValueError):
                collect(self.rows, "v0.1.1", self.artifacts, self.root / "missing", False)
            missing.rename(folder)
        (self.artifacts / "release-extra").mkdir()
        self.rejected()
        (self.artifacts / "release-extra").rmdir()
        shutil.rmtree(dist)
        (folder / "extra").touch()
        self.rejected()
