#!/usr/bin/env python3
"""Verify that every commit authored or committed by soirihiroka uses UTC (+0000) or JST (+0900)."""

import os
import subprocess
import sys

ALLOWED_OFFSETS = {"+0000", "-0000", "+0900"}


def is_soirihiroka(name: str, email: str) -> bool:
    return "soirihiroka" in name.lower() or "soirihiroka" in email.lower()


def main() -> int:
    commits = [line.strip() for line in sys.stdin if line.strip()]
    if not commits:
        return 0
    # The original push and its UTC repair run concurrently. Accept only the
    # exact replacement, and still validate every other commit in the push.
    if os.getenv("UTC_WEB_PUSH") == "true":
        from web_commit import wait_for_correction

        sha = os.environ["GITHUB_SHA"]
        if sha in commits:
            commits[commits.index(sha)] = wait_for_correction(sha)
    fmt = "%H%x1f%an%x1f%ae%x1f%ad%x1f%cn%x1f%ce%x1f%cd"
    out = subprocess.check_output(
        ["git", "show", "-s", f"--format={fmt}", "--date=raw", *commits],
        text=True,
    )
    failures: list[str] = []
    for line in out.splitlines():
        if not line:
            continue
        sha, an, ae, ad, cn, ce, cd = line.split("\x1f")
        a_offset = ad.split()[-1]
        c_offset = cd.split()[-1]
        if is_soirihiroka(an, ae) and a_offset not in ALLOWED_OFFSETS:
            failures.append(f"{sha[:12]}: author timezone must be UTC (+0000) or JST (+0900)")
        if is_soirihiroka(cn, ce) and c_offset not in ALLOWED_OFFSETS:
            failures.append(f"{sha[:12]}: committer timezone must be UTC (+0000) or JST (+0900)")
    if failures:
        for msg in failures:
            print(f"::error::{msg}", file=sys.stderr)
        return 1
    print(f"Verified commit timezones for {len(commits)} commit(s).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
