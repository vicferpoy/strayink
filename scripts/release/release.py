"""Prepare and check one Strayink release. Only the approved job writes to GitHub."""

import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib


FILES = ("Cargo.toml", "Cargo.lock", "README.md", "CHANGELOG.md")
CANDIDATE = Path("target/release-candidate")


def git(*args):
    return subprocess.check_output(["git", *args], text=True, encoding="utf-8").strip()


def version_number(version):
    if not re.fullmatch(r"(?:0|[1-9][0-9]{0,2})\.(?:0|[1-9][0-9]{0,2})\.(?:0|[1-9][0-9]{0,4})", version):
        raise SystemExit("Enter a version like 0.3.0 without a leading v.")
    major, minor, patch = map(int, version.split("."))
    if major > 255 or minor > 255 or patch > 65535:
        raise SystemExit("The version exceeds Windows Installer limits.")
    return major, minor, patch


def replace(path, old, new, count=1):
    text = Path(path).read_text(encoding="utf-8")
    if text.count(old) != count:
        raise SystemExit(f"Unexpected version or layout in {path}")
    Path(path).write_text(text.replace(old, new), encoding="utf-8")


def prepare(version, base, repo):
    old = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    if version_number(version) <= version_number(old):
        raise SystemExit(f"Choose a version newer than {old}.")
    if git("ls-remote", "--refs", "origin", f"refs/tags/v{version}", f"refs/heads/release/v{version}"):
        raise SystemExit(f"v{version} already exists. Retry the original run instead.")

    changelog = Path("CHANGELOG.md").read_text(encoding="utf-8")
    start = "## Unreleased\n"
    section = changelog.split(start, 1)[-1].partition(f"\n## {old}\n")
    if changelog.count(start) != 1 or not section[1] or re.search("^## ", section[0], re.M):
        raise SystemExit(f"Expected Unreleased followed by {old} in CHANGELOG.md.")
    changes = section[0].strip() or f"[Changes since {old}](https://github.com/{repo}/compare/v{old}...v{version})"
    replace("CHANGELOG.md", start + section[0], f"{start}\n## {version}\n\n{changes}\n")
    package = 'name = "strayink"\nversion = '
    for path in ("Cargo.toml", "Cargo.lock"):
        replace(path, package + f'"{old}"', package + f'"{version}"')
    replace("README.md", f"/releases/download/v{old}/Strayink-v{old}-",
            f"/releases/download/v{version}/Strayink-v{version}-", 3)
    replace("README.md", f"/releases/tag/v{old})", f"/releases/tag/v{version})")

    notes = Path("scripts/release/notes.md").read_text(encoding="utf-8")
    if notes.count("{{changes}}") != 1:
        raise SystemExit("Release notes need one {{changes}} placeholder.")
    Path("target").mkdir(exist_ok=True)
    Path("target/notes.md").write_text(notes.replace("{{version}}", version).replace("{{changes}}", changes),
                                       encoding="utf-8")

    # Carry exactly this commit to every runner without pushing a branch before review.
    git("-c", "user.name=github-actions[bot]", "-c", "user.email=41898282+github-actions[bot]@users.noreply.github.com",
        "commit", "-m", f"build: release strayink {version}", "--", *FILES)
    git("bundle", "create", "target/release.bundle", "HEAD", f"^{base}")
    return git("rev-parse", "HEAD"), old


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def downloads(version, linux):
    prefix = f"Strayink-v{version}"
    names = [f"{prefix}-macos-arm64.dmg", f"{prefix}-windows-x64.msi",
             f"{prefix}-windows-x64.exe", "NOTICES.txt"]
    if linux:
        names += [f"strayink_{version}_{arch}.deb" for arch in ("amd64", "arm64")]
    return names


def checksums(directory, names):
    return "".join(f"{digest(directory / name)}  {name}\n" for name in names)


def stage(version, linux, commit):
    builds = Path("target/builds")
    notices = builds / "notices"
    dist = CANDIDATE / "dist"
    dist.mkdir(parents=True)
    for name in ("notes.md", "release.bundle"):
        shutil.copyfile(notices / name, CANDIDATE / name)
    for system in ("Windows", "macOS", "LinuxX64", "LinuxARM64"):
        folder = builds / f"Strayink-{system}"
        if (folder / "commit.txt").read_text().strip() != commit:
            raise SystemExit(f"{system} built a different commit.")
    for arch, system in (("amd64", "LinuxX64"), ("arm64", "LinuxARM64")):
        package = f"strayink_{version}_{arch}.deb"
        folder = builds / f"Strayink-{system}"
        if (folder / f"{package}.sha256").read_text() != checksums(folder, [package]):
            raise SystemExit(f"Invalid checksum for {package}")
    if (builds / "Strayink-Windows/NOTICES.txt").read_bytes() != (notices / "NOTICES.txt").read_bytes():
        raise SystemExit("Windows notices do not match the release.")

    names = downloads(version, linux)
    for name in names:
        source, = builds.glob(f"Strayink-*/{name}")
        if not source.stat().st_size:
            raise SystemExit(f"Empty download: {name}")
        shutil.copyfile(source, dist / name)
    sums = checksums(dist, names)
    (dist / "SHA256SUMS.txt").write_text(sums)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
        print(f"## Strayink {version}\n\nCommit {commit}\n", file=summary)
        if os.environ["GITHUB_REF"] != "refs/heads/main":
            print("**Rehearsal.** This run cannot publish or change any branches or tags.\n", file=summary)
        else:
            print("Review the release-candidate artifact before approving deployment to release.\n", file=summary)
        if linux:
            print("**Includes both Linux testing packages.** Approval certifies launch, Wayland Window and KDE "
                  "Plasma Screen checks on a physical x86_64 PC with a real GPU. The amd64 candidate must share "
                  "clean frames or fail visibly before transmitting any unsafe frame.\n", file=summary)
        print((CANDIDATE / "notes.md").read_text(encoding="utf-8"), file=summary)
        print("~~~\n" + sums + "~~~", file=summary)


def api(path, *args):
    endpoint = f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}"
    return json.loads(subprocess.check_output(["gh", "api", endpoint, *args]))


def verify_assets(release, expected, commit, notes):
    if release["target_commitish"] != commit or release["body"].strip() != notes.strip():
        raise SystemExit("A different release already exists for this version.")
    for asset in release["assets"]:
        name = asset["name"]
        if name not in expected or asset["state"] != "uploaded" or asset["digest"] != expected[name]:
            raise SystemExit(f"Unexpected or damaged release asset: {name}")
    return expected.keys() - {asset["name"] for asset in release["assets"]}


def publish(version, linux, commit):
    # A missing environment is automatically recreated without protection by Actions.
    if os.environ["GITHUB_REF"] != "refs/heads/main" or os.environ["GITHUB_EVENT_NAME"] != "workflow_dispatch":
        raise SystemExit("Publication requires a manual run from main.")
    reviews = api(f"actions/runs/{os.environ['GITHUB_RUN_ID']}/approvals")
    if not any(review["state"] == "approved" and review["user"]["login"] == os.environ["GITHUB_REPOSITORY_OWNER"]
               and any(env["name"] == "release" for env in review["environments"])
               for review in reviews):
        raise SystemExit("Missing approval for the release environment.")
    base = os.environ["GITHUB_SHA"]
    git("bundle", "unbundle", str(CANDIDATE / "release.bundle"))
    if git("rev-list", "--parents", "-1", commit).split() != [commit, base] or set(
        git("diff", "--name-only", base, commit).splitlines()
    ) != set(FILES):
        raise SystemExit("The candidate does not match the reviewed base and release files.")

    dist = CANDIDATE / "dist"
    names = downloads(version, linux)
    if (dist / "SHA256SUMS.txt").read_text() != checksums(dist, names):
        raise SystemExit("The downloads have changed since review.")
    expected = {name: "sha256:" + digest(dist / name) for name in [*names, "SHA256SUMS.txt"]}
    tag = f"v{version}"
    main, branch, ref = "refs/heads/main", f"refs/heads/release/{tag}", f"refs/tags/{tag}"
    refs = {name: sha for sha, name in (line.split() for line in git(
        "ls-remote", "--refs", "origin", main, branch, ref
    ).splitlines())}
    promoted = refs.get(main) == refs.get(ref) == commit
    if not promoted and (refs.get(main) != base or ref in refs or refs.get(branch, commit) != commit):
        raise SystemExit("main moved or the version is taken. Start a fresh run from main.")

    notes = (CANDIDATE / "notes.md").read_text(encoding="utf-8")
    release = next((r for r in api("releases?per_page=100") if r["tag_name"] == tag), None)
    if release is None:
        # GitHub must know the commit before it can be the target of a draft.
        if not promoted and branch not in refs:
            git("push", "origin", f"{commit}:{branch}")
        release = api("releases", "-f", f"tag_name={tag}", "-f", f"target_commitish={commit}",
                      "-f", f"name=Strayink {version}", "-f", f"body={notes}", "-F", "draft=true")
    missing = verify_assets(release, expected, commit, notes)
    if not release["draft"]:
        if promoted and not missing:
            return release["html_url"]
        raise SystemExit("Refusing to modify a published release.")
    endpoint = f"releases/{release['id']}"
    if missing:
        subprocess.check_call(["gh", "release", "upload", tag, *(dist / name for name in sorted(missing))])
    draft = api(endpoint)
    if not draft["draft"] or draft["tag_name"] != tag or verify_assets(draft, expected, commit, notes):
        raise SystemExit("Incomplete draft. Retry the failed job.")

    # Move the README and tag together, only if no one changed the refs during the upload.
    if not promoted:
        git("push", "--atomic", f"--force-with-lease={main}:{base}", f"--force-with-lease={branch}:{commit}",
            f"--force-with-lease={ref}:", "origin", f"{commit}:{main}", f"{commit}:{ref}", f":{branch}")
    published = api(endpoint, "--method", "PATCH", "-F", "draft=false", "-f", "make_latest=true")
    if published["draft"] or published["tag_name"] != tag or verify_assets(published, expected, commit, notes):
        raise SystemExit("Unexpected published release. Check the release on GitHub.")
    return published["html_url"]


if __name__ == "__main__":
    version = os.environ["RELEASE_VERSION"]
    linux = os.environ.get("INCLUDE_LINUX") == "true"
    match sys.argv[1]:
        case "prepare":
            sha, previous = prepare(version, os.environ["GITHUB_SHA"], os.environ["GITHUB_REPOSITORY"])
            with open(os.environ["GITHUB_OUTPUT"], "a") as out:
                print(f"commit={sha}", file=out)
                print(f"previous={previous}", file=out)
        case "stage":
            stage(version, linux, os.environ["CANDIDATE"])
        case "publish":
            url = publish(version, linux, os.environ["CANDIDATE"])
            with open(os.environ["GITHUB_OUTPUT"], "a") as out:
                print(f"url={url}", file=out)
        case _:
            raise SystemExit("Expected prepare, stage or publish.")
