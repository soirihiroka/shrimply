"""Normalize a verified GitHub web commit without changing its tree or parents."""

import json
import os
import re
import subprocess
import time


def git(*args, data=None):
    return subprocess.check_output(["git", *args], input=data)


def remote_sha(ref):
    out = git("ls-remote", "origin", ref).decode().strip()
    return out.split()[0] if out else None


def utc_commit(sha, payload=None, *, write=True):
    raw = git("cat-file", "commit", sha) if payload is None else payload.encode()
    headers, message = raw.split(b"\n\n", 1)
    original = headers
    headers, count = re.subn(
        rb"(?m)^((?:author|committer) .* [0-9]+) [+-][0-9]{4}$", rb"\1 +0000", headers
    )
    if count != 2:
        raise ValueError("Expected one author and one committer")
    if original == headers:
        return sha
    # The original signature cannot authenticate new commit bytes.
    headers = re.sub(rb"\ngpgsig [^\n]*(?:\n [^\n]*)*", b"", headers)
    data = headers + b"\n\n" + message
    args = ["hash-object", "-t", "commit", *(["-w"] if write else []), "--stdin"]
    return git(*args, data=data).decode().strip()


def verified_web_commit(repo, sha):
    commit = json.loads(subprocess.check_output(["gh", "api", f"repos/{repo}/commits/{sha}"]))
    verification = commit["commit"]["verification"]
    if (
        (commit["author"] or {}).get("login") == "soirihiroka"
        and (commit["committer"] or {}).get("login") == "web-flow"
        and verification["verified"]
    ):
        return verification["payload"]
    return None


def wait_for_correction(sha):
    expected = utc_commit(sha)
    repo = os.environ["GITHUB_REPOSITORY"]
    if expected != sha and verified_web_commit(repo, sha):
        for _ in range(60):
            current = subprocess.check_output(
                ["gh", "api", f"repos/{repo}/git/ref/heads/main", "--jq", ".object.sha"],
                text=True,
            ).strip()
            if current == expected:
                return expected
            if current != sha:
                break
            time.sleep(5)
        raise SystemExit("::error::Expected UTC replacement did not reach main")
    return sha


def workflow_runs(repo, branch, sha, *, event=None):
    args = ["-f", f"branch={branch}", "-f", f"head_sha={sha}", "-f", "per_page=100"]
    if event:
        args.extend(["-f", f"event={event}"])
    pages = json.loads(
        subprocess.check_output(
            ["gh", "api", "--paginate", "--slurp", "--method", "GET", f"repos/{repo}/actions/runs", *args]
        )
    )
    return [run for page in pages for run in page["workflow_runs"]]


def main():
    branch = os.environ["BRANCH"]
    sha = os.environ["EXPECTED_SHA"]
    repo = os.environ["GITHUB_REPOSITORY"]
    ref = f"refs/heads/{branch}"
    git("check-ref-format", ref)
    if not re.fullmatch("[0-9a-f]{40}", sha):
        raise ValueError("Expected a full commit SHA")
    payload = verified_web_commit(repo, sha)
    if not payload:
        print("Skipping commit outside Soiri's verified GitHub web history")
        return
    new = utc_commit(sha, payload, write=False)
    if new == sha:
        return
    git("fetch", "--no-tags", "--depth=2", "origin", ref)
    current = git("rev-parse", "FETCH_HEAD").decode().strip()
    if current == sha:
        if new != utc_commit(sha, write=True):
            raise SystemExit("Signed payload differs from the raw commit")
        git("push", f"--force-with-lease={ref}:{sha}", "origin", f"{new}:{ref}")
        print(f"Normalized {sha} to {new}")
    elif current != new:
        raise SystemExit("Branch moved before normalization")

    # Same-tree pushes do not trigger path-filtered workflows. On retry,
    # dispatch only workflows that have not started on the corrected SHA.
    if branch not in ("main", "dev"):
        return
    dispatchable = {
        "check.yml", "android.yml", "macos.yml", "windows.yml", "flatpak.yml", "docs.yml",
        "compute-server.yml", "project-server.yml", "nix.yml", "nonfree-codecs.yml",
        "ebi-extensions.yml",
    }
    started = {run["workflow_id"] for run in workflow_runs(repo, branch, new)}
    for run in workflow_runs(repo, branch, sha, event="push"):
        workflow = run["path"].removeprefix(".github/workflows/")
        if workflow not in dispatchable:
            continue
        if run.get("status") != "completed":
            subprocess.run(
                ["gh", "run", "cancel", str(run["id"]), "--repo", repo],
                check=False,
            )
        if run["workflow_id"] in started:
            continue
        if remote_sha(ref) != new:
            raise SystemExit("Branch moved before workflow dispatch")
        cmd = ["gh", "workflow", "run", str(run["workflow_id"]), "--repo", repo, "--ref", branch]
        if workflow == "check.yml" and branch == "dev":
            cmd.extend(["-f", "platforms=linux"])
        elif workflow == "nonfree-codecs.yml":
            cmd.extend(["-f", "operation=auto"])
        subprocess.run(cmd, check=True)
        started.add(run["workflow_id"])


if __name__ == "__main__":
    main()
