import os
import re
from pathlib import Path
from xml.etree import ElementTree as ET
import json
import shutil

BASE_DIR = Path(__file__).resolve().parent.parent
SRC_DIR = BASE_DIR / "src"
DEST_DIR = BASE_DIR / "public"
TEMPLATE_FILE = SRC_DIR / "index.html"

INCLUDE_RE = re.compile(r"<!--\s*include\((.*?)\)\s*-->")

_NUM_RE = re.compile(r'^\s*([0-9]+(?:\.[0-9]+)?)\s*(px)?\s*$')
STROKED_ELEMENTS = ["path", "rect", "circle", "ellipse", "line", "polyline", "polygon"]

def count_icons_in_template(template_text: str) -> int:
    """Count how many icons will be included via <!-- include(...) --> blocks.

    Extras are not counted — they are hidden in the gallery by default.
    """
    matches = INCLUDE_RE.findall(template_text)
    total = 0
    for m in matches:
        path = m.strip()
        if path == "extras" or path.startswith("extras/"):
            continue
        p = (BASE_DIR / path).resolve()
        if p.is_dir():
            total += len(list(p.glob("*.svg")))
        elif p.is_file():
            total += 1
    return total

def _parse_length(val):
    if not val:
        return None
    m = _NUM_RE.match(val)
    if not m:
        return None
    return float(m.group(1))


def normalize_svg(svg_text: str, icon_name: str, extra: bool = False) -> str:
    """
    Ensure the inline svg has a viewBox if it has width/height,
    add a <title> with the icon name for tooltips,
    attach stroke min/mid/max for clamped stroke scaling (matching GTK),
    map gpa:stroke/gpa:fill attributes to CSS classes,
    and STRIP inline style attributes from primitives.
    Icons from extras/ are marked with the 'devkitextra' class so the
    gallery can keep them hidden until unlocked.
    """
    try:
        root = ET.fromstring(svg_text)
        if root.tag.lower().endswith("svg"):
            attrib = root.attrib

            # mark extras so the gallery can hide them by default
            if extra:
                existing_class = attrib.get("class", "")
                attrib["class"] = (existing_class + " devkitextra").strip()

            # ensure viewBox
            if "viewBox" not in attrib:
                w_attr = attrib.get("width")
                h_attr = attrib.get("height")
                w = _parse_length(w_attr)
                h = _parse_length(h_attr)
                if w and h:
                    def _fmt(n):
                        return str(int(n)) if n.is_integer() else str(n)
                    root.set("viewBox", f"0 0 {_fmt(w)} {_fmt(h)}")
                    attrib.pop("width", None)
                    attrib.pop("height", None)
                    if "preserveAspectRatio" not in attrib:
                        root.set("preserveAspectRatio", "xMidYMid meet")

            # insert <title> if missing
            if not any(child.tag.lower().endswith("title") for child in root):
                title_el = ET.Element("title")
                title_el.text = icon_name
                root.insert(0, title_el)

            # Scope internal IDs to avoid collisions when multiple SVGs
            # are inlined into the same HTML page.  Only rewrite IDs that
            # are actually referenced via url(#...) or xlink:href, so we
            # don't bloat every element with a long prefixed id.
            prefix = icon_name + "__"
            # Collect all url(#...) and xlink:href="#..." references
            _URL_REF_RE = re.compile(r'url\(#([^)]+)\)')
            _HREF_REF_RE = re.compile(r'^#(.+)')
            referenced_ids = set()
            for el in root.iter():
                for attr_val in el.attrib.values():
                    for m in _URL_REF_RE.finditer(attr_val):
                        ref = m.group(1)
                        if not ref.startswith('gpa:'):
                            referenced_ids.add(ref)
                    hm = _HREF_REF_RE.match(attr_val)
                    if hm and not hm.group(1).startswith('gpa:'):
                        referenced_ids.add(hm.group(1))
            # Rewrite the ids and their references
            if referenced_ids:
                # First pass: rename id attributes
                for el in root.iter():
                    eid = el.get('id')
                    if eid and eid in referenced_ids:
                        el.set('id', prefix + eid)
                # Second pass: update url(#...) and href references
                for el in root.iter():
                    for attr_name, attr_val in list(el.attrib.items()):
                        new_val = attr_val
                        for ref_id in referenced_ids:
                            new_val = new_val.replace(
                                f'url(#{ref_id})', f'url(#{prefix}{ref_id})')
                            if new_val == f'#{ref_id}':
                                new_val = f'#{prefix}{ref_id}'
                        if new_val != attr_val:
                            el.set(attr_name, new_val)

            # Build parent map so we can detect elements inside <defs>
            parent_map = {child: parent for parent in root.iter() for child in parent}

            def _is_inside_defs(element):
                """Return True if *element* is inside <defs> but NOT inside
                a <mask> or <clipPath> (those render visually and need
                stroke-width scaling, style stripping, etc.)."""
                cur = element
                while cur in parent_map:
                    cur = parent_map[cur]
                    tag = cur.tag.lower().split("}")[-1]
                    # Masks and clipPaths contain visible geometry
                    if tag in ("mask", "clippath"):
                        return False
                    if tag == "defs":
                        return True
                return False

            # Process all elements for gpa attributes, stroke multipliers, and style stripping
            for el in root.iter():
                tag_local = el.tag.lower().split("}")[-1]
                
                # Strip inline style attributes, but preserve them inside <defs>
                # (masks, filters, clip-paths rely on style for rendering).
                # Before removing, extract SVG-relevant properties as attributes.
                if "style" in el.attrib and not _is_inside_defs(el):
                    style_str = el.attrib["style"]
                    # Parse CSS properties from style
                    SVG_STYLE_PROPS = {
                        'fill', 'fill-opacity', 'fill-rule',
                        'stroke', 'stroke-width', 'stroke-linecap',
                        'stroke-linejoin', 'stroke-miterlimit',
                        'stroke-dasharray', 'stroke-dashoffset',
                        'stroke-opacity', 'opacity', 'paint-order',
                    }
                    for prop_decl in style_str.split(';'):
                        prop_decl = prop_decl.strip()
                        if ':' not in prop_decl:
                            continue
                        prop_name, prop_val = prop_decl.split(':', 1)
                        prop_name = prop_name.strip()
                        prop_val = prop_val.strip()
                        # Only promote SVG presentation properties that
                        # aren't already set as attributes
                        if prop_name in SVG_STYLE_PROPS and prop_name not in el.attrib:
                            el.set(prop_name, prop_val)
                    del el.attrib["style"]
                
                # Skip all further processing for elements inside <defs>
                # (masks, filters, clip-paths must not be modified by
                # stroke-width scaling, gpa class mapping, etc.)
                if _is_inside_defs(el):
                    continue
                
                # Map gpa:stroke and gpa:fill to CSS classes
                classes = []
                existing_class = el.attrib.get("class", "")
                if existing_class:
                    classes.append(existing_class)
                
                # Check for gpa:stroke attribute (with and without namespace)
                gpa_stroke = None
                gpa_fill = None
                
                for attr_name, attr_value in list(el.attrib.items()):
                    if attr_name.endswith('}stroke') or attr_name == 'gpa:stroke':
                        gpa_stroke = attr_value
                        del el.attrib[attr_name]
                    elif attr_name.endswith('}fill') or attr_name == 'gpa:fill':
                        gpa_fill = attr_value
                        del el.attrib[attr_name]

                # Detect url(#gpa:foreground) in stroke attribute (new GTK format)
                stroke_val = el.attrib.get('stroke', '')
                if 'url(#gpa:foreground)' in stroke_val:
                    gpa_stroke = 'foreground'
                    # Replace with just the fallback color
                    fallback = re.sub(r'url\(#gpa:foreground\)\s*', '', stroke_val).strip()
                    if fallback:
                        el.set('stroke', fallback)
                    else:
                        el.set('stroke', 'currentColor')

                # Detect url(#gpa:foreground) in fill attribute (new GTK format)
                fill_val = el.attrib.get('fill', '')
                if 'url(#gpa:foreground)' in fill_val:
                    gpa_fill = 'foreground'
                    fallback = re.sub(r'url\(#gpa:foreground\)\s*', '', fill_val).strip()
                    if fallback:
                        el.set('fill', fallback)
                    else:
                        el.set('fill', 'currentColor')
                
                # Add appropriate classes based on gpa attributes
                if gpa_stroke == 'foreground':
                    classes.append('foreground-stroke')
                if gpa_fill == 'foreground':
                    classes.append('foreground-fill')
                elif gpa_fill == 'none' or gpa_fill == 'transparent':
                    classes.append('transparent-fill')
                
                # Set the class attribute if we have classes
                if classes:
                    el.set("class", " ".join(classes))
                
                # Annotate stroked elements with min/mid/max for clamped scaling.
                # Only process elements that have an explicit stroke-width
                # or gpa:stroke-width — elements without any stroke
                # declaration (like fill rects behind masks) must be skipped
                # to avoid giving them a visible stroke via the slider.
                has_gpa_sw = any(
                    a.endswith('}stroke-width') or a == 'gpa:stroke-width'
                    for a in el.attrib
                )
                sw_raw = el.attrib.get("stroke-width")
                if tag_local in STROKED_ELEMENTS and (sw_raw or has_gpa_sw):
                    try:
                        # Strip 'px' suffix (new GTK format)
                        sw_val = float(re.sub(r'px$', '', sw_raw.strip())) if sw_raw else 2.0
                    except Exception:
                        sw_val = 2.0

                    stroke_min = None
                    stroke_mid = sw_val
                    stroke_max = None

                    # Parse gpa:stroke-width="min mid max" triplet
                    for attr_name in list(el.attrib):
                        if attr_name.endswith('}stroke-width') or attr_name == 'gpa:stroke-width':
                            parts = el.attrib[attr_name].split()
                            try:
                                if len(parts) == 3:
                                    stroke_min = float(parts[0])
                                    stroke_mid = float(parts[1])
                                    stroke_max = float(parts[2])
                                elif len(parts) == 1:
                                    stroke_mid = float(parts[0])
                            except ValueError:
                                pass
                            break

                    # Fallback attributes
                    for attr_name, attr_value in list(el.attrib.items()):
                        if attr_name.endswith('}stroke-minwidth') or attr_name == 'gpa:stroke-minwidth':
                            try:
                                if attr_value.endswith('%'):
                                    stroke_min = stroke_min or stroke_mid * float(attr_value[:-1]) / 100
                                else:
                                    stroke_min = stroke_min or float(attr_value)
                            except ValueError:
                                pass
                        elif attr_name.endswith('}stroke-maxwidth') or attr_name == 'gpa:stroke-maxwidth':
                            try:
                                if attr_value.endswith('%'):
                                    stroke_max = stroke_max or stroke_mid * float(attr_value[:-1]) / 100
                                else:
                                    stroke_max = stroke_max or float(attr_value)
                            except ValueError:
                                pass

                    # Pick up data-stroke-min/max already in source (new GTK format)
                    if stroke_min is None and 'data-stroke-min' in el.attrib:
                        try:
                            stroke_min = float(el.attrib['data-stroke-min'])
                        except ValueError:
                            pass
                    if stroke_max is None and 'data-stroke-max' in el.attrib:
                        try:
                            stroke_max = float(el.attrib['data-stroke-max'])
                        except ValueError:
                            pass

                    # Default to 50%/150% of mid if not specified
                    if stroke_min is None:
                        stroke_min = stroke_mid * 0.5
                    if stroke_max is None:
                        stroke_max = stroke_mid * 1.5

                    el.set("data-stroke-mid", str(stroke_mid))
                    el.set("data-stroke-min", str(stroke_min))
                    el.set("data-stroke-max", str(stroke_max))

            # Serialize
            out = ET.tostring(root, encoding="unicode")

            # Remove namespace prefixes
            out = re.sub(r"</ns\d+:", "</", out)
            out = re.sub(r"<ns\d+:", "<", out)

            return out
        return svg_text
    except Exception:
        # Fallback if XML parsing fails
        if "<title>" not in svg_text.lower():
            svg_text = re.sub(r'(<svg\b[^>]*>)',
                              rf'\1<title>{icon_name}</title>',
                              svg_text, count=1)
        # Note: RegEx style stripping is riskier, so we rely on the XML loop above.
        return svg_text

def expand_includes(text: str) -> str:
    def replacer(match):
        path = match.group(1).strip()
        is_extra = path == "extras" or path.startswith("extras/")
        p = (BASE_DIR / path).resolve()
        if p.is_dir():
            parts = []
            # Sort by modification time (newest first)
            svg_files = sorted(p.glob("*.svg"), key=lambda f: f.stat().st_mtime, reverse=True)
            for svgfile in svg_files:
                icon_name = svgfile.stem
                raw = svgfile.read_text(encoding="utf-8")
                parts.append(normalize_svg(raw, icon_name, extra=is_extra))
            return "\n".join(parts)
        elif p.is_file():
            icon_name = p.stem
            raw = p.read_text(encoding="utf-8")
            return normalize_svg(raw, icon_name, extra=is_extra)
        else:
            return f"<!-- missing include: {path} -->"
    return INCLUDE_RE.sub(replacer, text)

def extract_keywords_from_svg(svg_path):
    """
    Extract keywords from:
    1. Old gpa:keywords attribute
    2. New RDF metadata format (dc:subject > rdf:Bag > rdf:li)
    """
    try:
        tree = ET.parse(svg_path)
        root = tree.getroot()

        keywords = set()

        # -------------------------------------------------
        # 1. Old format: gpa:keywords attribute
        # -------------------------------------------------
        namespaces = [
            '{https://www.gtk.org/grappa}keywords',
            '{https://gitlab.gnome.org/GNOME/gpa}keywords',
            '{http://www.gtk.org/grappa}keywords',
        ]

        for ns in namespaces:
            value = root.get(ns)
            if value:
                keywords.update(
                    kw.strip() for kw in value.split() if kw.strip()
                )

        # Also fallback: any attribute ending with "keywords"
        for attr_name, attr_value in root.attrib.items():
            if attr_name.endswith('keywords') and attr_value:
                keywords.update(
                    kw.strip() for kw in attr_value.split() if kw.strip()
                )

        # -------------------------------------------------
        # 2. New RDF metadata format
        # -------------------------------------------------
        # Namespace map (common RDF/DC variants)
        ns = {
            "rdf": "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
            "dc": "http://purl.org/dc/elements/1.1/",
            "cc": "http://creativecommons.org/ns#",
        }

        # Find all rdf:li inside dc:subject
        for li in root.findall(".//rdf:li", ns):
            if li.text:
                keywords.update(
                    kw.strip() for kw in li.text.split() if kw.strip()
                )

        return sorted(keywords)

    except Exception as e:
        print(f"Warning: Could not parse {svg_path}: {e}")
        return []


def generate_icons_json(icons_dirs='icons', output_file='_data/icons.json'):
    """
    Generate JSON file from SVG icons in one or more directories.

    Args:
        icons_dirs: Directory (or list of directories) containing SVG icon files
        output_file: Output JSON file path
    """
    if isinstance(icons_dirs, (str, Path)):
        icons_dirs = [icons_dirs]

    icons_data = []

    for icons_dir in icons_dirs:
        icons_path = Path(icons_dir)

        if not icons_path.exists():
            print(f"Warning: Directory '{icons_dir}' does not exist, skipping")
            continue

        svg_files = sorted(icons_path.glob('*.svg'))
        print(f"Processing {len(svg_files)} SVG files from '{icons_dir}'...")

        for svg_file in svg_files:
            filename = svg_file.stem
            keywords = extract_keywords_from_svg(svg_file)

            icon_entry = {
                'name': filename,
                'context': 'actions',
                'tags': keywords if keywords else []
            }

            icons_data.append(icon_entry)

            if keywords:
                print(f"  {filename}: {len(keywords)} tags")
            else:
                print(f"  {filename}: no keywords found")

    output_path = Path(output_file)
    output_path.parent.mkdir(parents=True, exist_ok=True)

    # Write JSON file
    with open(output_file, 'w', encoding='utf-8') as f:
        json.dump(icons_data, f, ensure_ascii=False, indent=2)

    print(f"\nGenerated {output_file} with {len(icons_data)} icons")

def main():
    import sys

    DEST_DIR.mkdir(parents=True, exist_ok=True)
    html = TEMPLATE_FILE.read_text(encoding="utf-8")

    # Count icons before expanding includes
    icon_count = count_icons_in_template(html)

    # Replace placeholder
    html = html.replace("<!-- ICON_COUNT -->", str(icon_count))

    # Expand includes
    output = expand_includes(html)

    out_file = DEST_DIR / TEMPLATE_FILE.name
    out_file.write_text(output, encoding="utf-8")
    print(f"Built → {out_file}")

    icons_dir = sys.argv[1] if len(sys.argv) > 1 else 'icons'
    json_file = sys.argv[2] if len(sys.argv) > 2 else 'icons/icons_dev_kit.json'

    generate_icons_json([icons_dir, 'extras'], json_file)
    shutil.copy(json_file, DEST_DIR)
    shutil.copy('src/gnome.css', DEST_DIR)
    shutil.copy('src/card.png', DEST_DIR)



if __name__ == "__main__":
    main()

