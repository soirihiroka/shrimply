#!/usr/bin/env python3
"""
Update SVG icon metadata with the author of the *first* commit that touched
each file, and set the license to CC0.

Author attribution strategy
────────────────────────────
For each SVG the script runs:

    git log --follow --format=%an -- <file>

The *last* line of that output is the oldest (first) commit for that file,
which is used as the author regardless of who made later edits.
--follow means renames in history are transparent.

If a file has no git history (untracked) it is skipped with a warning.

SVG format cases handled
─────────────────────────
  Case 1 – New format, fully populated:
    cc:license and dc:creator already present → update values in place

  Case 2 – New format, partially populated:
    cc:Work exists but cc:license / dc:creator absent → insert them

  Case 3 – Old format:
    Keywords in gpa:keywords attribute on root <svg>, not in RDF metadata
    → migrate keywords into dc:subject/rdf:Bag/rdf:li
    → remove gpa:keywords from root <svg>
    → insert cc:license and dc:creator

Usage:
    python update_svg_metadata.py [icons_dir] [git_repo_dir]

Defaults:
    icons_dir    = ./icons
    git_repo_dir = .   (current directory)
"""

import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

# ── Constants ────────────────────────────────────────────────────────────────

CC0_URL = "https://creativecommons.org/publicdomain/zero/1.0/"

GPA_NS            = "https://www.gtk.org/grappa"
GPA_KEYWORDS_ATTR = f"{{{GPA_NS}}}keywords"

NS = {
    "rdf": "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
    "cc":  "http://creativecommons.org/ns#",
    "dc":  "http://purl.org/dc/elements/1.1/",
    "svg": "http://www.w3.org/2000/svg",
}

# Register so ElementTree serialises with short prefixes
ET.register_namespace("",    "http://www.w3.org/2000/svg")  # default → no prefix on SVG elements
ET.register_namespace("svg", "http://www.w3.org/2000/svg")
ET.register_namespace("rdf", NS["rdf"])
ET.register_namespace("cc",  NS["cc"])
ET.register_namespace("dc",  NS["dc"])
ET.register_namespace("gpa", GPA_NS)


def q(ns_key: str, local: str) -> str:
    """Clark-notation qualified name: q('rdf','RDF') → '{http://...}RDF'"""
    return f"{{{NS[ns_key]}}}{local}"


# ── Git helper ────────────────────────────────────────────────────────────────

def get_first_author(svg_path: Path, repo_dir: Path) -> str | None:
    """
    Return the author name from the oldest commit that touched *svg_path*.
    Uses --follow to track renames. Returns None if the file is untracked.
    """
    result = subprocess.run(
        ["git", "log", "--follow", "--format=%an", "--", str(svg_path)],
        cwd=repo_dir,
        capture_output=True,
        text=True,
    )
    names = [ln.strip() for ln in result.stdout.splitlines() if ln.strip()]
    if not names:
        return None
    return names[-1]  # last line = oldest = first commit


# ── ElementTree helpers ───────────────────────────────────────────────────────

def find_or_create(parent: ET.Element, tag: str, index: int | None = None) -> ET.Element:
    """Return the first child matching *tag*, creating it if absent."""
    child = parent.find(tag)
    if child is None:
        child = ET.Element(tag)
        if index is not None:
            parent.insert(index, child)
        else:
            parent.append(child)
    return child


# ── Per-file migration logic ──────────────────────────────────────────────────

def migrate_gpa_keywords(root: ET.Element, cc_work: ET.Element) -> None:
    """
    Case 3: move gpa:keywords from the root <svg> attribute into
    dc:subject/rdf:Bag/rdf:li, then remove the attribute.
    gpa:keywords is treated as the source of truth for old-format files.
    """
    keywords_str = root.get(GPA_KEYWORDS_ATTR, "").strip()
    if not keywords_str:
        return

    dc_subject = find_or_create(cc_work, q("dc", "subject"))
    rdf_bag    = find_or_create(dc_subject, q("rdf", "Bag"))

    # Replace any existing rdf:li children
    for li in rdf_bag.findall(q("rdf", "li")):
        rdf_bag.remove(li)

    ET.SubElement(rdf_bag, q("rdf", "li")).text = keywords_str
    del root.attrib[GPA_KEYWORDS_ATTR]


def set_license_and_author(cc_work: ET.Element, author: str) -> None:
    """Insert or update cc:license and dc:creator/cc:Agent/dc:title."""
    cc_license = find_or_create(cc_work, q("cc", "license"), index=0)
    cc_license.set(q("rdf", "resource"), CC0_URL)

    dc_creator = find_or_create(cc_work,    q("dc", "creator"))
    cc_agent   = find_or_create(dc_creator, q("cc", "Agent"))
    dc_title   = find_or_create(cc_agent,   q("dc", "title"))
    dc_title.text = author


def update_svg(svg_path: Path, repo_dir: Path) -> bool:
    """
    Determine the first-commit author for *svg_path*, then update its
    metadata. Returns True on success.
    """
    # ── Resolve author from git history ──────────────────────────────────────
    # Pass the path relative to repo_dir so git log resolves it correctly
    try:
        rel_path = svg_path.resolve().relative_to(repo_dir.resolve())
    except ValueError:
        rel_path = svg_path  # outside repo_dir — use as-is and hope for the best

    author = get_first_author(rel_path, repo_dir)
    if author is None:
        print(f"  SKIP  : {svg_path.name}  (no git history — untracked file?)")
        return False

    # ── Parse SVG ────────────────────────────────────────────────────────────
    try:
        tree = ET.parse(svg_path)
    except ET.ParseError as e:
        print(f"  WARN  : {svg_path.name}  (parse error: {e})")
        return False

    root = tree.getroot()

    # ── Locate / create metadata spine ───────────────────────────────────────
    metadata = root.find("metadata")
    if metadata is None:
        metadata = root.find(q("svg", "metadata"))
    if metadata is None:
        metadata = ET.SubElement(root, "metadata")

    rdf_rdf = find_or_create(metadata, q("rdf", "RDF"))
    cc_work = find_or_create(rdf_rdf,  q("cc",  "Work"))

    # ── Case 3: migrate gpa:keywords if present ───────────────────────────────
    migrate_gpa_keywords(root, cc_work)

    # ── Cases 1 & 2: set / update license + author ───────────────────────────
    set_license_and_author(cc_work, author)

    # ── Serialise ────────────────────────────────────────────────────────────
    try:
        ET.indent(tree, space="  ")   # Python ≥ 3.9
    except AttributeError:
        pass

    text = ET.tostring(root, encoding="unicode", xml_declaration=False)

    # ElementTree may prefix SVG-namespace elements with "svg:" — strip it.
    text = re.sub(r"<(/?)svg:", r"<\1", text)
    text = re.sub(r'\s*xmlns:svg="http://www\.w3\.org/2000/svg"', "", text)

    svg_path.write_text(text, encoding="utf-8")
    return True


# ── Main ──────────────────────────────────────────────────────────────────────

def main() -> None:
    icons_dir = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("./icons")
    repo_dir  = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(".")

    if not icons_dir.exists():
        print(f"Error: icons directory '{icons_dir}' does not exist.", file=sys.stderr)
        sys.exit(1)

    if not (repo_dir / ".git").exists():
        print(f"Warning: '{repo_dir}' does not look like a git repo root.", file=sys.stderr)

    svgs = sorted(icons_dir.glob("*.svg"))
    if not svgs:
        print(f"No SVG files found in '{icons_dir}'.")
        sys.exit(0)

    print(f"Processing {len(svgs)} SVG files in '{icons_dir}' ...")

    updated  = 0
    skipped  = 0
    failed   = 0
    for svg in svgs:
        ok = update_svg(svg, repo_dir)
        if ok:
            updated += 1
            # Peek at what author was written for the confirmation line
            try:
                _root = ET.parse(svg).getroot()
                _meta = _root.find("metadata")
                if _meta is None:
                    _meta = _root.find(q("svg", "metadata"))
                _title = (
                    _meta
                    .find(q("rdf", "RDF")).find(q("cc", "Work"))
                    .find(q("dc", "creator")).find(q("cc", "Agent"))
                    .find(q("dc", "title"))
                )
                author_written = _title.text if _title is not None else "?"
            except Exception:
                author_written = "?"
            print(f"  Updated : {svg.name:<40}  author → {author_written}")
        else:
            # SKIP or WARN already printed inside update_svg
            skipped += 1

    print(f"\nDone. {updated} updated, {skipped} skipped/failed out of {len(svgs)} files.")
    print(f"  License → '{CC0_URL}'")


if __name__ == "__main__":
    main()
