"""Exercise the release against a local Git remote. Only GitHub's API and uploads are simulated."""

import contextlib
import hashlib
import os
from pathlib import Path
import shutil
import tempfile
import tomllib
import unittest
from unittest.mock import patch

import release
from release import CANDIDATE, git


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        project = Path(__file__).resolve().parents[2]
        self.enterContext(contextlib.chdir(self.enterContext(tempfile.TemporaryDirectory())))
        git("init", "-q", "-b", "main")
        git("config", "commit.gpgsign", "false")
        git("config", "core.autocrlf", "false")
        Path("scripts/release").mkdir(parents=True)
        for path in (*release.FILES, "scripts/release/notes.md"):
            shutil.copyfile(project / path, path)
        git("add", ".")
        git("-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "-qm", "base")
        self.base = git("rev-parse", "HEAD")
        git("clone", "--bare", "-q", ".", "remote.git")
        git("remote", "add", "origin", "remote.git")
        self.enterContext(patch.dict(os.environ, {
            "GITHUB_EVENT_NAME": "workflow_dispatch", "GITHUB_REF": "refs/heads/main",
            "GITHUB_REPOSITORY_OWNER": "owner", "GITHUB_RUN_ID": "42", "GITHUB_SHA": self.base,
            "GITHUB_STEP_SUMMARY": "summary.md",
        }))
        self.old = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
        prefix, patch_number = self.old.rsplit(".", 1)
        self.version = f"{prefix}.{int(patch_number) + 1}"
        self.approval = {"state": "approved", "user": {"login": "owner"}, "environments": [{"name": "release"}]}
        self.api = self.enterContext(patch.object(release, "api"))
        self.upload = self.enterContext(patch("subprocess.check_call"))

    def candidate(self):
        sha, previous = release.prepare(self.version, self.base, "owner/strayink")
        self.assertEqual(previous, self.old)
        self.assertIn(f"/releases/tag/v{self.version})", git("show", "HEAD:README.md"))
        self.assertIn(f"## Unreleased\n\n## {self.version}\n", git("show", "HEAD:CHANGELOG.md"))
        self.assertNotIn("{{version}}", Path("target/notes.md").read_text(encoding="utf-8"))
        builds = Path("target/builds")
        notices = builds / "notices"
        notices.mkdir(parents=True)
        for name in ("notes.md", "release.bundle"):
            shutil.copyfile(Path("target") / name, notices / name)
        (notices / "NOTICES.txt").write_bytes(b"licenses")
        for system in ("Windows", "macOS", "LinuxX64", "LinuxARM64"):
            folder = builds / f"Strayink-{system}"
            folder.mkdir()
            (folder / "commit.txt").write_text(sha)
        windows = builds / "Strayink-Windows"
        (windows / "NOTICES.txt").write_bytes(b"licenses")
        for suffix in ("exe", "msi"):
            (windows / f"Strayink-v{self.version}-windows-x64.{suffix}").write_bytes(suffix.encode())
        (builds / f"Strayink-macOS/Strayink-v{self.version}-macos-arm64.dmg").write_bytes(b"dmg")
        for arch, runner in (("amd64", "X64"), ("arm64", "ARM64")):
            deb = builds / f"Strayink-Linux{runner}/strayink_{self.version}_{arch}.deb"
            deb.write_bytes(arch.encode())
            deb.with_suffix(".deb.sha256").write_text(f"{hashlib.sha256(deb.read_bytes()).hexdigest()}  {deb.name}\n")
        return sha

    def test_refuse_bad_versions_before_changing_files(self):
        for version in ("", self.old, "0.0.0", "v1.0.0", "01.2.3", "1.2.3\nx=y", "256.0.0", "1.1.65536"):
            with self.subTest(version=version), self.assertRaises(SystemExit):
                release.prepare(version, self.base, "owner/strayink")
        self.assertEqual(git("diff", "HEAD"), "")

    def test_no_approval_no_publish(self):
        self.api.return_value = [dict(self.approval, environments=[{"name": "preview"}]),
                                 dict(self.approval, user={"login": "someone-else"})]
        with self.assertRaisesRegex(SystemExit, "Missing approval"):
            release.publish(self.version, False, self.base)

    def test_rehearsal_never_publishes_even_with_approval(self):
        os.environ["GITHUB_REF"] = "refs/heads/preview"
        self.api.return_value = [self.approval]
        with self.assertRaisesRegex(SystemExit, "from main"):
            release.publish(self.version, False, self.base)

    def test_stale_build_or_bad_sidecar_blocks_review(self):
        sha = self.candidate()
        marker = Path("target/builds/Strayink-Windows/commit.txt")
        marker.write_text(self.base)
        with self.assertRaisesRegex(SystemExit, "different commit"):
            release.stage(self.version, True, sha)
        shutil.rmtree(CANDIDATE)
        marker.write_text(sha)
        next(Path("target/builds/Strayink-LinuxARM64").glob("*.deb")).write_bytes(b"changed")
        with self.assertRaisesRegex(SystemExit, "Invalid checksum"):
            release.stage(self.version, True, sha)

    def test_changed_download_or_moved_main_blocks_promotion(self):
        self.api.return_value = [self.approval]
        sha = self.candidate()
        release.stage(self.version, False, sha)
        self.assertEqual({file.suffix for file in (CANDIDATE / "dist").iterdir()}, {".txt", ".msi", ".exe", ".dmg"})
        git("push", "-q", "origin", "HEAD:main")
        with self.assertRaisesRegex(SystemExit, "main moved"):
            release.publish(self.version, False, sha)
        (CANDIDATE / "dist/NOTICES.txt").write_bytes(b"changed")
        with self.assertRaisesRegex(SystemExit, "changed since review"):
            release.publish(self.version, False, sha)
        self.assertEqual(git("ls-remote", "--tags", "origin"), "")

    def test_retry_after_upload_and_after_promotion(self):
        sha = self.candidate()
        release.stage(self.version, True, sha)
        dist = CANDIDATE / "dist"
        tag = f"v{self.version}"
        draft = {"id": 5, "tag_name": tag, "target_commitish": sha, "draft": True, "assets": [],
                 "body": (CANDIDATE / "notes.md").read_text(encoding="utf-8")}
        self.api.side_effect = [[self.approval], [], draft, ConnectionError()]
        with self.assertRaises(ConnectionError):
            release.publish(self.version, True, sha)
        self.assertEqual(git("--git-dir=remote.git", "rev-parse", "main"), self.base)
        self.assertEqual(git("ls-remote", "--tags", "origin"), "")
        for arg in self.upload.call_args.args[0][4:]:
            filename, _, label = str(arg).partition("#")
            path = Path(filename)
            draft["assets"].append({"name": path.name, "state": "uploaded", "label": label,
                                    "digest": "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest()})
        self.assertEqual({a["name"] for a in draft["assets"]}, {file.name for file in dist.iterdir()})
        self.assertEqual({a["label"] for a in draft["assets"] if a["label"]}, {
            f"strayink_{self.version}_amd64.deb (experimental)", f"strayink_{self.version}_arm64.deb (experimental)",
        })

        damaged = dict(draft, assets=[dict(draft["assets"][0], digest="sha256:wrong")])
        self.api.side_effect = [[self.approval], [damaged]]
        with self.assertRaisesRegex(SystemExit, "damaged release asset"):
            release.publish(self.version, True, sha)
        self.assertEqual(git("--git-dir=remote.git", "rev-parse", "main"), self.base)

        self.api.side_effect = [[self.approval], [draft], draft, ConnectionError()]
        with self.assertRaises(ConnectionError):
            release.publish(self.version, True, sha)
        self.assertEqual(git("--git-dir=remote.git", "show-ref").splitlines(),
                         [f"{sha} refs/heads/main", f"{sha} refs/tags/{tag}"])
        self.api.side_effect = [[self.approval], [draft], draft, dict(draft, draft=False, html_url="published")]
        self.assertEqual(release.publish(self.version, True, sha), "published")
        self.upload.assert_called_once()
