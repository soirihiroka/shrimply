import xml.etree.ElementTree as ET

from checklib import Checker, iter_icons

SVG_NS = "http://www.w3.org/2000/svg"

checker = Checker()

for icon in iter_icons():
    try:
        root = ET.parse(icon).getroot()
    except ET.ParseError as e:
        checker.error(icon, f"cannot parse SVG: {e}")
        continue

    if root.tag != f"{{{SVG_NS}}}svg":
        checker.error(icon, f'missing xmlns="{SVG_NS}"')
        continue

    for elem in root.iter():
        tag = elem.tag
        if isinstance(tag, str) and ":" in tag and not tag.startswith("{"):
            checker.error(icon, f"uses prefixed SVG element <{tag}>")
            break

checker.exit()
