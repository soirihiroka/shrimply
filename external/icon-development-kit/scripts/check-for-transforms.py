import xml.etree.ElementTree as ET

from checklib import Checker, element_label, iter_icons

checker = Checker()

for icon in iter_icons():
    try:
        root = ET.parse(icon).getroot()
    except ET.ParseError as e:
        checker.error(icon, f"cannot parse SVG: {e}")
        continue

    for child in root:
        transform = child.attrib.get("transform")
        if transform and transform != "none":
            checker.error(
                icon,
                f"{element_label(child)} has transform=\"{transform}\" "
                "(GtkSymbolicPaintable does not support transform attributes)",
            )

checker.exit()
