import os
from pathlib import Path
from xml.etree import ElementTree as ET

# Define the base directory and icons directory
BASE_DIR = Path(__file__).resolve().parent.parent
ICONS_DIR = BASE_DIR / "icons"

def parse_length(val):
    if not val:
        return None
    try:
        return float(val)
    except ValueError:
        return None

def normalize_svg(svg_text, icon_name):
    """
    Normalize the SVG content to ensure it has a viewBox and title,
    and strip out unwanted attributes like stroke and fill.
    """
    try:
        root = ET.fromstring(svg_text)
        if root.tag.lower().endswith("svg"):
            attrib = root.attrib

            # Ensure viewBox
            if "viewBox" not in attrib:
                w_attr = attrib.get("width")
                h_attr = attrib.get("height")
                w = parse_length(w_attr)
                h = parse_length(h_attr)
                if w and h:
                    def _fmt(n):
                        return str(int(n)) if n.is_integer() else str(n)
                    root.set("viewBox", f"0 0 {_fmt(16)} {_fmt(16)}")  # Use 16x16 viewBox
                    attrib.pop("width", None)
                    attrib.pop("height", None)

            # Insert title
            if not any(child.tag.lower().endswith("title") for child in root):
                title_el = ET.Element("title")
                title_el.text = icon_name
                root.insert(0, title_el)

            # Recursive function to strip out stroke and fill attributes
            def remove_styles(element):
                if 'stroke' in element.attrib:
                    del element.attrib['stroke']
                if 'fill' in element.attrib:
                    del element.attrib['fill']
                for child in element:
                    remove_styles(child)

            # Apply the style removal to all elements
            remove_styles(root)

            # Serialize and remove namespaces
            out = ET.tostring(root, encoding="unicode")
            out = re.sub(r"</ns\d+:", "</", out)
            out = re.sub(r"<ns\d+:", "<", out)

            return out
        return svg_text
    except Exception as e:
        print(f"Error normalizing SVG for {icon_name}: {e}")
        return svg_text

def create_sprite(icons_dir, output_file):
    """
    Create an SVG sprite from the icons in a directory.

    Args:
        icons_dir: Directory containing SVG icon files
        output_file: Output file path for the sprite
    """
    symbols = []

    # Process each SVG file in the directory
    for svgfile in sorted(icons_dir.glob("*.svg")):
        icon_name = svgfile.stem
        raw_svg = svgfile.read_text(encoding="utf-8")
        normalized_svg = normalize_svg(raw_svg, icon_name)

        # Create a symbol element
        symbol_start = f'<symbol id="{icon_name}" viewBox="0 0 16 16">'
        symbol_end = '</symbol>'

        # Remove the <svg> and </svg> tags, keeping only the contents
        contents = re.sub(r'</?svg[^>]*>', '', normalized_svg).strip()

        symbol_content = f"{symbol_start}\n{contents}\n{symbol_end}"

        symbols.append(symbol_content)

    # Combine all symbols into one SVG sprite file
    svg_header = '''<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">
'''
    svg_footer = '</svg>'

    sprite_content = svg_header + "\n".join(symbols) + svg_footer

    # Write the sprite to a file
    output_file = BASE_DIR / "public" / "gnome-icons.svg"
    with open(output_file, 'w', encoding='utf-8') as f:
        f.write(sprite_content)

    print(f"SVG sprite created at {output_file}")

if __name__ == "__main__":
    import sys
    import re

    output = sys.argv[1] if len(sys.argv) > 1 else 'public/gnome-icons.svg'
    create_sprite(ICONS_DIR, output)

