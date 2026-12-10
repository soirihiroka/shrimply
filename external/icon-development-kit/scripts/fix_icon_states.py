#!/usr/bin/env python3
"""
fix_icon_states.py
------------------
Walk a folder of Grappa (.svg) icon files and normalise state naming:

  • Detects whether states are already named or only numbered.
  • Maps numeric state 0  → 'outline'
  • Maps numeric state 1  → 'filled'  (if that state has mostly filled shapes)
              otherwise  → keeps a generic 'state1' fallback
  • Any remaining numeric states get a generic name 'state<N>'.
  • Ensures 'empty' is the FIRST entry in gpa:state-names (implying all
    shapes hidden; no per-element changes needed for that state).
  • Leaves gpa:stroke-width and all non-state gpa: attributes untouched.

Usage
-----
  python fix_icon_states.py  /path/to/icons            # dry-run
  python fix_icon_states.py  /path/to/icons  --write   # overwrite in-place
  python fix_icon_states.py  /path/to/icons  --out-dir /path/to/fixed
"""

import argparse
import io
import re
import sys
from pathlib import Path
from xml.etree import ElementTree as ET

# ── Namespace setup ────────────────────────────────────────────────────────────

GPA_NS  = "https://www.gtk.org/grappa"
GPA_PFX = f"{{{GPA_NS}}}"

ET.register_namespace("gpa", GPA_NS)
ET.register_namespace("",    "http://www.w3.org/2000/svg")
ET.register_namespace("svg", "http://www.w3.org/2000/svg")
ET.register_namespace("rdf", "http://www.w3.org/1999/02/22-rdf-syntax-ns#")
ET.register_namespace("cc",  "http://creativecommons.org/ns#")
ET.register_namespace("dc",  "http://purl.org/dc/elements/1.1/")

def G(local: str) -> str:
    return f"{GPA_PFX}{local}"

# Attributes that hold values that are NOT state-name lists — never touch them.
NON_STATE_ATTRS = {
    G("stroke-width"), G("stroke-minwidth"), G("stroke-maxwidth"),
    G("version"), G("state"), G("fill"), G("stroke"),
    G("transition-type"), G("transition-duration"),
    G("transition-delay"), G("transition-easing"),
    G("animation-repeat"), G("animation-segment"),
    G("state-names"),   # handled separately
}

# ── Shape-analysis helpers ─────────────────────────────────────────────────────

FILL_NONE = {"none", "transparent", ""}

def _has_fill(elem: ET.Element) -> bool:
    """True if the element carries a visible solid fill."""
    gpa_fill = elem.get(G("fill"), "").strip().lower()
    if gpa_fill in FILL_NONE:
        return False
    if gpa_fill:
        return True
    svg_fill = elem.get("fill", "").strip().lower()
    return bool(svg_fill) and svg_fill not in FILL_NONE


def _shapes_for_state(root: ET.Element, token: str) -> list:
    """Elements whose gpa:states contains *token* as a whole word."""
    pat = re.compile(r"(?<!\S)" + re.escape(token) + r"(?!\S)")
    return [e for e in root.iter() if pat.search(e.get(G("states"), ""))]


def _majority_filled(shapes: list) -> bool:
    if not shapes:
        return False
    return sum(1 for s in shapes if _has_fill(s)) > len(shapes) / 2

# ── State-detection ────────────────────────────────────────────────────────────

def _all_numeric_state_tokens(root: ET.Element) -> set[str]:
    """
    Collect every token that looks like an integer from gpa:states attributes
    across the whole tree.
    """
    tokens: set[str] = set()
    for elem in root.iter():
        for tok in elem.get(G("states"), "").split():
            if re.fullmatch(r"\d+", tok):
                tokens.add(tok)
    return tokens


def _root_has_named_states(root: ET.Element) -> bool:
    """
    True when the root already carries a gpa:state-names attribute whose
    tokens are all non-numeric names (i.e. the file is already 'named').
    """
    val = root.get(G("state-names"), "").strip()
    if not val:
        return False
    return not all(re.fullmatch(r"\d+", t) for t in val.split())


def _build_name_map(root: ET.Element) -> dict[str, str]:
    """
    Build token→name mapping for every numeric state found.
      "0" → "outline"
      "1" → "filled" if its shapes are mostly filled, else "state1"
      "N" → "stateN"
    """
    tokens = _all_numeric_state_tokens(root)

    # Also consider the root gpa:state value (may be a number even when
    # no per-element gpa:states attributes exist).
    root_state = root.get(G("state"), "").strip()
    if re.fullmatch(r"\d+", root_state):
        tokens.add(root_state)

    mapping: dict[str, str] = {}
    for tok in tokens:
        n = int(tok)
        if n == 0:
            mapping[tok] = "outline"
        elif n == 1:
            shapes = _shapes_for_state(root, tok)
            mapping[tok] = "filled" if _majority_filled(shapes) else "state1"
        else:
            mapping[tok] = f"state{n}"
    return mapping


def _ordered_names(mapping: dict[str, str]) -> list[str]:
    """State names sorted by their original numeric index."""
    return [mapping[str(n)] for n in sorted(int(k) for k in mapping)]

# ── Mutation helpers ───────────────────────────────────────────────────────────

def _apply_renaming(root: ET.Element, mapping: dict[str, str]) -> int:
    """
    Rewrite numeric tokens in gpa:states attributes throughout the tree.
    Returns count of modified elements.
    """
    changed = 0
    for elem in root.iter():
        attr = G("states")
        if attr in NON_STATE_ATTRS:
            continue
        raw = elem.get(attr)
        if raw is None:
            continue
        tokens = raw.split()
        if not tokens:
            continue
        # Only rewrite if all non-special tokens are numeric
        rewritable = all(t == "none" or re.fullmatch(r"\d+", t) for t in tokens)
        if not rewritable:
            continue
        new_val = " ".join(mapping.get(t, t) for t in tokens)
        if new_val != raw:
            elem.set(attr, new_val)
            changed += 1
    return changed


def _set_state_names(root: ET.Element, ordered: list[str]) -> str:
    """
    Write gpa:state-names with 'outline' first, 'empty' second, then the rest.
    Returns the final string.
    """
    rest  = [n for n in ordered if n not in ("outline", "empty")]
    final = ["outline"] + rest + ["empty"]
    val   = " ".join(final)
    root.set(G("state-names"), val)
    return val


def _fix_named_state_names(root: ET.Element) -> tuple[bool, str]:
    """
    For files that already have named states: ensure order is
    'outline' first, 'empty' second, everything else after.
    Returns (changed, new_value).
    """
    existing = root.get(G("state-names"), "").split()
    if not existing:
        val = "outline empty"
        root.set(G("state-names"), val)
        return True, val

    # Build desired order: outline, empty, then whatever remains
    rest      = [n for n in existing if n not in ("outline", "empty")]
    has_outline = "outline" in existing
    has_empty   = "empty"   in existing

    reordered = []
    if has_outline:
        reordered.append("outline")
    else:
        reordered.insert(0, "outline")
    reordered += rest
    reordered.append("empty")   # always last

    val = " ".join(reordered)
    if val == " ".join(existing):
        return False, val   # already correct

    root.set(G("state-names"), val)
    return True, val


def _rename_root_state(root: ET.Element, mapping: dict[str, str]) -> None:
    """Rename the scalar gpa:state on the root <svg> element if numeric."""
    val = root.get(G("state"), "").strip()
    if val in mapping:
        root.set(G("state"), mapping[val])


def _reset_root_state_to_zero(root: ET.Element) -> bool:
    """
    The root gpa:state must always be the integer index 0 (= outline).
    Returns True if a change was made.
    """
    if root.get(G("state"), "").strip() == "0":
        return False
    root.set(G("state"), "0")
    return True


# SVG shape/container tags that can carry gpa:states.
SHAPE_LOCAL_NAMES = {
    "path", "circle", "rect", "ellipse", "line",
    "polyline", "polygon", "use", "g", "image", "text",
}


def _local(elem: ET.Element) -> str:
    """Return the local tag name, stripping any Clark-notation namespace."""
    tag = elem.tag
    return tag.split("}", 1)[1] if tag.startswith("{") else tag


def _add_missing_states(root: ET.Element, non_empty_states: list[str]) -> int:
    """
    For every shape element that has NO gpa:states attribute, add one listing
    all non-empty states.  Prevents the editor enumerating 2^N combinations.
    Returns count of elements updated.
    """
    states_val = " ".join(non_empty_states)
    changed = 0
    for elem in root.iter():
        if _local(elem) not in SHAPE_LOCAL_NAMES:
            continue
        if elem.get(G("states")) is None:
            elem.set(G("states"), states_val)
            changed += 1
    return changed


def _strip_empty_from_states(root: ET.Element) -> int:
    """
    Remove 'empty' from every element's gpa:states list.
    The empty state is implied by absence — no element should list it.
    Returns count of elements changed.
    """
    changed = 0
    for elem in root.iter():
        raw = elem.get(G("states"))
        if raw is None:
            continue
        tokens = raw.split()
        if "empty" not in tokens:
            continue
        elem.set(G("states"), " ".join(t for t in tokens if t != "empty"))
        changed += 1
    return changed

# ── Serialisation ──────────────────────────────────────────────────────────────

def _write(tree: ET.ElementTree, dst: Path) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    tree.write(str(dst), encoding="unicode", xml_declaration=False,
               short_empty_elements=False)

# ── Per-file entry point ───────────────────────────────────────────────────────

def process_file(src: Path, dst: Path, dry_run: bool = False) -> str:
    try:
        tree = ET.parse(str(src))
    except ET.ParseError as exc:
        return f"SKIP (parse error: {exc})"

    root = tree.getroot()

    if root.get(G("version")) is None:
        return "SKIP (not a Grappa icon — no gpa:version)"

    notes = []

    if _root_has_named_states(root):
        # ── Already-named file ──
        changed, new_val = _fix_named_state_names(root)
        if changed:
            notes.append(f"state-names → '{new_val}'")
    else:
        # ── Numeric file: full renaming pass ──
        mapping = _build_name_map(root)
        if not mapping:
            # No state info at all — stateless icon, bootstrap as outline-only
            root.set(G("state-names"), "outline empty")
            root.set(G("state"), "0")
            notes.append("bootstrapped state-names: 'outline empty'")
        else:
            n_elems = _apply_renaming(root, mapping)
            _rename_root_state(root, mapping)
            ordered = _ordered_names(mapping)
            state_names = _set_state_names(root, ordered)

            renames = ", ".join(f"{k}>{v}" for k, v in sorted(mapping.items(), key=lambda x: int(x[0])))
            notes.append(f"RENAMED ({renames}), state-names: '{state_names}'")
            if n_elems:
                notes.append(f"{n_elems} element(s) renamed")

    # ── Passes that apply to ALL files (named or freshly converted) ──
    all_state_names = root.get(G("state-names"), "").split()
    non_empty = [s for s in all_state_names if s != "empty"]

    n_stripped = _strip_empty_from_states(root)
    if n_stripped:
        notes.append(f"stripped 'empty' from {n_stripped} element gpa:states")

    n_added = _add_missing_states(root, non_empty)
    if n_added:
        notes.append(f"added gpa:states to {n_added} element(s)")

    if _reset_root_state_to_zero(root):
        notes.append("gpa:state reset to '0'")

    if not notes:
        return "OK (already normalised)"

    if not dry_run:
        _write(tree, dst)

    return " | ".join(notes)

# ── CLI ────────────────────────────────────────────────────────────────────────

def main() -> None:
    parser = argparse.ArgumentParser(
        description="Normalise Grappa icon state names from numbers to words.",
        epilog="With no --write / --out-dir the script runs as a dry-run."
    )
    parser.add_argument("icon_dir",
                        help="Folder containing .svg icon files (searched recursively).")
    parser.add_argument("--write", action="store_true",
                        help="Overwrite files in-place.")
    parser.add_argument("--out-dir", default=None,
                        help="Write fixed files here (preserves folder structure).")
    args = parser.parse_args()

    src_root = Path(args.icon_dir).resolve()
    if not src_root.is_dir():
        print(f"ERROR: '{src_root}' is not a directory.", file=sys.stderr)
        sys.exit(1)

    out_root: Path | None
    if args.out_dir:
        out_root = Path(args.out_dir).resolve()
    elif args.write:
        out_root = None   # in-place
    else:
        out_root = None   # dry-run — dst unused

    dry_run = not args.write and not args.out_dir

    svg_files = sorted(src_root.rglob("*.svg"))
    if not svg_files:
        print("No .svg files found.")
        return

    mode = "DRY-RUN" if dry_run else ("IN-PLACE" if args.write else f"→ {out_root}")
    print(f"[{mode}] {len(svg_files)} SVG file(s) in '{src_root}'\n")

    counts = {"ok": 0, "changed": 0, "skipped": 0}
    for svg_path in svg_files:
        rel = svg_path.relative_to(src_root)
        dst = svg_path if (args.write and not args.out_dir) else \
              (out_root / rel if out_root else svg_path)

        status = process_file(svg_path, dst, dry_run=dry_run)
        print(f"  {rel}: {status}")

        if   status.startswith("OK"):   counts["ok"]      += 1
        elif status.startswith("SKIP"): counts["skipped"] += 1
        else:                           counts["changed"]  += 1

    total = len(svg_files)
    print(f"\nDone. {total} file(s): "
          f"{counts['changed']} changed, "
          f"{counts['ok']} already-OK, "
          f"{counts['skipped']} skipped.")
    if dry_run:
        print("Run with --write (or --out-dir) to apply changes.")


if __name__ == "__main__":
    main()
