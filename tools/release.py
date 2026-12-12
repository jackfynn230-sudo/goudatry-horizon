"""Publish a goudatry version for Jace (and anyone): one command from merged, pushed main.

    python tools/release.py minor      # 0.1.0 -> 0.2.0   (a new phase or feature)
    python tools/release.py patch      # 0.2.0 -> 0.2.1   (fixes)
    python tools/release.py 0.3.0      # an exact version

What it does, in order (it stops at the first problem, before anything is published):
1. Checks: on main, main is pushed and up to date with origin, horizon-mod.toml has no
   uncommitted edits, the tag doesn't exist yet. Other files may have uncommitted edits
   (another session's work): they are never packed, because the package is made from the commit.
2. Bumps `version` in horizon-mod.toml, commits only that file, and pushes it.
3. Packs that commit into dist/goudatry-<version>.hmod, tags it v<version>, pushes the tag and
   publishes a public GitHub release with the .hmod attached. The launcher's "Add from GitHub"
   (and `mods update-github`) installs the newest release.
4. Installs the same .hmod into GTmod and rebuilds it, so Jack plays exactly the released version.
   Skip with --no-gtmod. The launcher window must be closed for the build (it rewrites settings).

Commits use the repo's git config (the private GitHub noreply address). Never put personal paths
or emails in the repo: it is public.
"""
import argparse
import json
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import install_gtmod as ig  # noqa: E402

ROOT = ig.ROOT
REPO = "jackfynn230-sudo/goudatry-horizon"
LAUNCHER = os.path.join(os.environ["LOCALAPPDATA"], "Programs", "Horizon Launcher", "horizon-launcher.exe")
TRAILER = "\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"


def run(*cmd: str, capture: bool = True) -> str:
    r = subprocess.run(cmd, cwd=ROOT, capture_output=capture, text=True)
    if r.returncode != 0:
        sys.exit(f"failed: {' '.join(cmd)}\n{(r.stderr or '') + (r.stdout or '')}")
    return (r.stdout or "").strip()


def next_version(current: str, how: str) -> str:
    if re.fullmatch(r"\d+\.\d+\.\d+", how):
        return how
    major, minor, patch = (int(x) for x in current.split("."))
    if how == "major":
        return f"{major + 1}.0.0"
    if how == "minor":
        return f"{major}.{minor + 1}.0"
    if how == "patch":
        return f"{major}.{minor}.{patch + 1}"
    sys.exit("version must be major, minor, patch or X.Y.Z")


def launcher_running() -> bool:
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq horizon-launcher.exe"], capture_output=True, text=True).stdout
    return "horizon-launcher.exe" in out


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("version", help="major | minor | patch | X.Y.Z")
    ap.add_argument("--notes", default="", help="release notes (what changed, what to test)")
    ap.add_argument("--no-gtmod", action="store_true", help="don't install and build into GTmod")
    args = ap.parse_args()

    # 1. checks
    if run("git", "rev-parse", "--abbrev-ref", "HEAD") != "main":
        sys.exit("release from main only")
    run("git", "fetch", "-q", "origin")
    if run("git", "rev-parse", "HEAD") != run("git", "rev-parse", "origin/main"):
        sys.exit("main differs from origin/main: pull or push first")
    if run("git", "status", "--porcelain", "--", "horizon-mod.toml"):
        sys.exit("horizon-mod.toml has uncommitted edits")
    current = ig.manifest_value("version")
    version = next_version(current, args.version)
    tag = f"v{version}"
    if run("git", "tag", "-l", tag) or subprocess.run(["gh", "release", "view", tag, "-R", REPO], capture_output=True).returncode == 0:
        sys.exit(f"{tag} already exists")
    if not args.no_gtmod and launcher_running():
        sys.exit("close the Horizon launcher window first (it rewrites settings), or pass --no-gtmod")

    # 2. bump, commit only the manifest, push
    path = os.path.join(ROOT, "horizon-mod.toml")
    text = open(path, encoding="utf-8").read()
    text = re.sub(r'^version\s*=\s*"[^"]+"', f'version = "{version}"', text, count=1, flags=re.M)
    open(path, "w", encoding="utf-8").write(text)
    run("git", "commit", "-q", "-m", f"Release {tag}{TRAILER}", "--", "horizon-mod.toml")
    run("git", "push", "-q", "origin", "main")
    sha = run("git", "rev-parse", "HEAD")

    # 3. package that commit, tag, publish
    hmod = ig.package(sha)
    run("git", "tag", "-a", tag, "-m", f"goudatry {version}", sha)
    run("git", "push", "-q", "origin", tag)
    notes = args.notes or f"goudatry {version}."
    notes += (
        "\n\n**Install (once):** Horizon launcher → Mods → Add from GitHub → "
        f"`https://github.com/{REPO}`, then Build. Native code: the launcher asks you to trust it."
        "\n**Update:** the launcher's update for GitHub mods, or `horizon-launcher mods update-github goudatry`, then Build."
        "\nNeeds the Dec 6 Nightly (11cd443) or a later Horizon with its mod SDK. Everyone playing together needs the same version."
    )
    run("gh", "release", "create", tag, hmod, "-R", REPO, "--title", f"goudatry {version}", "--notes", notes, "--verify-tag")
    print(f"published https://github.com/{REPO}/releases/tag/{tag}")

    # 4. GTmod gets exactly the released file
    if not args.no_gtmod:
        ig.install(hmod, "gtmod", sha)
        print(run(LAUNCHER, "native-build", "--instance", "gtmod").splitlines()[-1])
        listing = json.loads(run(LAUNCHER, "--json", "instance", "list"))
        listing = listing.get("instances", listing) if isinstance(listing, dict) else listing
        pin = next((i.get("version") for i in listing if (i.get("name") or "").lower() == "gtmod"), None)
        print(f"GTmod plays {pin}")


if __name__ == "__main__":
    main()
