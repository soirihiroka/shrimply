#!/usr/bin/env python3
"""Validate and extract Tumbleweed (main) release notes from PR descriptions."""

import json
import os
import re
import subprocess
import sys

SECTION_RE = re.compile(r"^(#{1,3})\s+release\s+notes?\s*$", re.IGNORECASE)
HEADING_RE = re.compile(r"^(#{1,6})\s+")
FENCE_RE = re.compile(r"^\s*(`{3,}|~{3,})")
COMMENT_RE = re.compile(r"<!--.*?-->", re.DOTALL)
PLACEHOLDER_RE = re.compile(r"^(?:tbd|todo|n/?a|none|wip|placeholder)$", re.IGNORECASE)
LIST_PREFIX_RE = re.compile(r"^(?:[-*+]|\d+[.)])\s*")


def extract_release_notes(body: str) -> str:
    cleaned = COMMENT_RE.sub("", body.replace("\r\n", "\n")).strip()
    lines = cleaned.splitlines()
    start = None
    end = len(lines)
    level = 0
    fence = None
    for i, line in enumerate(lines):
        if m := FENCE_RE.match(line):
            marker = m.group(1)
            if fence is None:
                fence = (marker[0], len(marker))
            elif marker[0] == fence[0] and len(marker) >= fence[1]:
                fence = None
            continue
        if fence is not None:
            continue
        if start is None:
            if m := SECTION_RE.match(line):
                level = len(m.group(1))
                start = i + 1
        elif (m := HEADING_RE.match(line)) and len(m.group(1)) <= level:
            end = i
            break

    section = "\n".join(lines[start:end] if start is not None else lines).strip()

    has_content = False
    for raw_line in section.splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        item = LIST_PREFIX_RE.sub("", line).strip()
        if any(ch.isalnum() for ch in item) and not PLACEHOLDER_RE.fullmatch(item):
            has_content = True
            break

    if not has_content:
        raise ValueError(
            "Pull requests to main require non-empty release notes in the PR description "
            "(see .agents/skills/release-notes/SKILL.md)."
        )
    return section


def notes_for_commit(sha: str) -> str:
    repo = os.environ.get("GH_REPO") or os.environ.get("GITHUB_REPOSITORY")
    if not repo:
        raise ValueError("GH_REPO or GITHUB_REPOSITORY must be set")
    proc = subprocess.run(
        ["gh", "api", "--paginate", "--slurp", f"repos/{repo}/commits/{sha}/pulls"],
        stdout=subprocess.PIPE,
        text=True,
        check=True,
    )
    pulls = [
        pr
        for page in json.loads(proc.stdout)
        for pr in page
        if pr.get("base", {}).get("ref") == "main" and pr.get("merged_at")
    ]
    if not pulls:
        raise ValueError(
            f"No merged pull request targeting main found for commit {sha[:12]}; "
            "main (Tumbleweed) releases require a PR with release notes "
            "(see .agents/skills/release-notes/SKILL.md)."
        )
    pulls.sort(
        key=lambda pr: (pr.get("merge_commit_sha") == sha, pr.get("merged_at", "")),
        reverse=True,
    )
    return extract_release_notes(pulls[0].get("body") or "")


def main() -> int:
    try:
        match sys.argv[1:]:
            case ["check"]:
                body = os.environ["PR_BODY"] if "PR_BODY" in os.environ else sys.stdin.read()
                extract_release_notes(body)
                return 0
            case ["for-commit", sha]:
                print(notes_for_commit(sha))
                return 0
            case _:
                print("Usage: release-notes.py <check | for-commit SHA>", file=sys.stderr)
                return 2
    except (ValueError, subprocess.CalledProcessError) as err:
        print(f"::error::{err}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
