from dataclasses import dataclass

import xml.etree.ElementTree as ET

from checklib import Checker, element_name, iter_icons

GPA = "{https://www.gtk.org/grappa}"

checker = Checker()


@dataclass
class AttributeInfo:
    icon: object
    name: str
    fill: str = ""
    stroke: str = ""
    gpa_fill: str = ""
    gpa_stroke: str = ""


icons = []

for icon in iter_icons():
    try:
        root = ET.parse(icon).getroot()
    except ET.ParseError as e:
        checker.error(icon, f"cannot parse SVG: {e}")
        continue

    for child in root:
        attrib = AttributeInfo(icon=icon, name=element_name(child))

        if classes_str := child.attrib.get("class"):
            for class_ in classes_str.split():
                if class_.endswith("-stroke"):
                    attrib.stroke = class_.removesuffix("-stroke")
                if class_.endswith("-fill"):
                    attrib.fill = class_.removesuffix("-fill")

        if gpa_stroke := child.attrib.get(f"{GPA}stroke"):
            attrib.gpa_stroke = gpa_stroke

        if gpa_fill := child.attrib.get(f"{GPA}fill"):
            attrib.gpa_fill = gpa_fill

        icons.append(attrib)

for attr in icons:
    if attr.stroke and attr.gpa_stroke != attr.stroke:
        message = (
            f"<{attr.name}/> has a {attr.stroke}-stroke class but no "
            f"gpa:stroke={attr.stroke} attribute"
        )
        # The accent class was only added in 4.22 so we should allow it for now. See
        # https://docs.gtk.org/gtk4/enum.SymbolicColor.html for more details
        if attr.stroke == "foreground" and attr.gpa_stroke == "accent":
            checker.warning(attr.icon, message)
        else:
            checker.error(attr.icon, message)

    if attr.fill and attr.fill != "transparent" and attr.gpa_fill != attr.fill:
        checker.error(
            attr.icon,
            f"<{attr.name}/> has a {attr.fill}-fill class but no "
            f"gpa:fill={attr.fill} attribute",
        )

checker.exit()
