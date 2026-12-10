#!/usr/bin/env python3
"""
migrate_visibility.py

Replace the .not-initial-state CSS class mechanism with visibility="hidden"
XML attributes on SVG elements that are not visible in the default state.

For each SVG:
  1. Remove the <style> block containing .not-initial-state
  2. Remove 'not-initial-state' from class attributes
  3. Set visibility="hidden" on elements whose gpa:states does NOT include
     the default state; remove it from elements that ARE in the default state

Usage:
    python migrate_visibility.py icons/                 # dry-run
    python migrate_visibility.py icons/ --apply         # write changes
"""

import argparse
import re
import sys
from pathlib import Path

# ---------------------------------------------------------------------------
# Patterns
# ---------------------------------------------------------------------------

STYLE_BLOCK_RE = re.compile(
    r'\s*<(?:svg:)?style[^>]*>\s*'
    r'\.not-initial-state\s*\{\s*'
    r'(?:visibility:\s*hidden|display:\s*none)\s*;?\s*'
    r'\}\s*'
    r'</(?:svg:)?style\s*>\s*\n?',
    re.DOTALL | re.IGNORECASE,
)

STATE_NAMES_RE = re.compile(r'''(?:gpa|ns\d+):state-names=(['"])([^'"]*)\1''')
STATE_INDEX_RE = re.compile(r'''(?:gpa|ns\d+):state=(['"])(\d+)\1''')
GPA_STATES_RE = re.compile(r'''(?:gpa|ns\d+):states=(['"])([^'"]*)\1''')

OPEN_TAG_RE = re.compile(r'<([\w:-]+)(\s[^>]*)?\s*/?>', re.DOTALL)

SKIP_TAGS = {'defs', 'metadata', 'title', 'desc', 'style', 'svg:defs', 'svg:metadata', 'svg:title', 'svg:desc', 'svg:style'}


def get_default_state(text: str) -> str | None:
    names_m = STATE_NAMES_RE.search(text)
    if not names_m:
        return None
    names = names_m.group(2).split()
    if not names:
        return None
    idx_m = STATE_INDEX_RE.search(text)
    idx = int(idx_m.group(2)) if idx_m else 0
    return names[idx] if idx < len(names) else names[0]


# ---------------------------------------------------------------------------
# Pass 1: Remove <style> block
# ---------------------------------------------------------------------------

def remove_style_block(text: str) -> tuple[str, bool]:
    new, n = STYLE_BLOCK_RE.subn('\n', text, count=1)
    return new, n > 0


# ---------------------------------------------------------------------------
# Pass 2: Remove 'not-initial-state' from class attributes
# ---------------------------------------------------------------------------

def _clean_class_attr(m: re.Match) -> str:
    prefix = m.group(1)   # everything before class="
    classes = m.group(2).split()
    classes = [c for c in classes if c != 'not-initial-state']
    if not classes:
        return prefix.rstrip()
    return f'{prefix}class="{" ".join(classes)}"'


NOT_INITIAL_CLASS_RE = re.compile(
    r'((?:^|[^<])*?)'
    r'class="([^"]*\bnot-initial-state\b[^"]*)"',
)

def remove_class_from_elements(text: str) -> tuple[str, bool]:
    def _fix(m):
        quote = m.group(1)
        classes = [c for c in m.group(2).split() if c != 'not-initial-state']
        if not classes:
            return ''
        return f' class={quote}{" ".join(classes)}{quote}'

    new_text = re.sub(
        r'''(\s*)class=(['"])([^'"]*\bnot-initial-state\b[^'"]*)\2''',
        lambda m: (
            '' if not [c for c in m.group(3).split() if c != 'not-initial-state']
            else m.group(1) + 'class=' + m.group(2) + ' '.join(
                c for c in m.group(3).split() if c != 'not-initial-state'
            ) + m.group(2)
        ),
        text,
    )
    return new_text, new_text != text


# ---------------------------------------------------------------------------
# Pass 3: Add/remove visibility="hidden" based on gpa:states
# ---------------------------------------------------------------------------

def fix_visibility(text: str, default_state: str) -> tuple[str, bool]:
    changed = False

    def _remove_vis_hidden(tag_text: str) -> tuple[str, bool]:
        new = re.sub(r"""\s+visibility=["']hidden["']""", '', tag_text)
        if new == tag_text:
            new = re.sub(r"""visibility=["']hidden["']\s*""", '', tag_text)
        return new, new != tag_text

    def process_tag(m: re.Match) -> str:
        nonlocal changed
        full = m.group(0)
        tag_name = m.group(1)
        local_tag = tag_name.lower().split(':')[-1]

        # Never add visibility to non-rendering containers
        is_skip = local_tag in SKIP_TAGS or tag_name.lower() in SKIP_TAGS
        if is_skip:
            full, did = _remove_vis_hidden(full)
            if did:
                changed = True
            return full

        states_m = GPA_STATES_RE.search(full)
        if not states_m:
            return full

        states = states_m.group(2).replace(',', ' ').split()
        in_default = default_state in states

        if not in_default:
            if 'visibility="hidden"' not in full and "visibility='hidden'" not in full:
                rest = full[len('<' + tag_name):]
                full = f'<{tag_name} visibility="hidden"{rest}'
                changed = True
        else:
            full, did = _remove_vis_hidden(full)
            if did:
                changed = True

        return full

    new_text = OPEN_TAG_RE.sub(process_tag, text)
    return new_text, changed


# ---------------------------------------------------------------------------
# Per-file processing
# ---------------------------------------------------------------------------

def process_file(path: Path, apply: bool) -> tuple[bool, list[str]]:
    try:
        original = path.read_text(encoding='utf-8')
    except Exception as e:
        return False, [f'ERROR reading: {e}']

    default_state = get_default_state(original)
    if default_state is None:
        return False, ['skip (no gpa:state-names)']

    notes = []
    text = original

    text, did = remove_style_block(text)
    if did:
        notes.append('removed <style> block')

    text, did = remove_class_from_elements(text)
    if did:
        notes.append('removed not-initial-state from class attrs')

    text, did = fix_visibility(text, default_state)
    if did:
        notes.append(f'updated visibility attrs (default={default_state})')

    if text == original:
        return False, ['already clean']

    if apply:
        path.write_text(text, encoding='utf-8')

    return True, notes


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument('directory', help='Directory containing SVG files')
    parser.add_argument('--apply', action='store_true', help='Write changes (default: dry-run)')
    args = parser.parse_args()

    root = Path(args.directory)
    if not root.is_dir():
        sys.exit(f"Error: '{root}' is not a directory.")

    svg_files = sorted(root.rglob('*.svg'))
    if not svg_files:
        sys.exit(f'No .svg files found under {root}')

    mode = 'APPLY' if args.apply else 'DRY-RUN'
    print(f'\n{"=" * 60}')
    print(f'  Mode          : {mode}')
    print(f'  Directory     : {root.resolve()}')
    print(f'  Default state : determined per-file from gpa:state-names')
    print(f'  SVG files     : {len(svg_files)}')
    print(f'{"=" * 60}\n')

    changed_count = 0
    for svg_path in svg_files:
        rel = svg_path.relative_to(root)
        did_change, notes = process_file(svg_path, apply=args.apply)
        status = ' | '.join(notes)
        if did_change:
            changed_count += 1
            prefix = '[FIXED]' if args.apply else '[WOULD FIX]'
        else:
            prefix = '[OK]'
        print(f'  {prefix} {rel}: {status}')

    print(f'\n{"=" * 60}')
    print(f"  Files {'modified' if args.apply else 'that would change'}: {changed_count} / {len(svg_files)}")
    print(f'{"=" * 60}\n')

    if not args.apply and changed_count:
        print('Run with --apply to write changes.\n')


if __name__ == '__main__':
    main()
