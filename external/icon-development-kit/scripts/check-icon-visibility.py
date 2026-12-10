import xml.etree.ElementTree as ET

from checklib import Checker, element_label, element_name, iter_icons

GPA = "{https://www.gtk.org/grappa}"

SHAPE_TAGS = {"path", "circle", "rect", "ellipse", "line", "polyline", "polygon", "use", "g", "image", "text"}
SKIP_TAGS = {"defs", "metadata", "title", "desc", "style"}

checker = Checker()

for icon in iter_icons():
    try:
        root = ET.parse(icon).getroot()
    except ET.ParseError as e:
        checker.error(icon, f"cannot parse SVG: {e}")
        continue

    state_names_str = root.get(f"{GPA}state-names", "").strip()
    if not state_names_str:
        continue

    state_names = state_names_str.split()
    state_index_str = root.get(f"{GPA}state", "0").strip()
    try:
        state_index = int(state_index_str)
    except ValueError:
        state_index = 0

    if state_index >= len(state_names):
        checker.error(
            icon,
            f"gpa:state={state_index} out of range for gpa:state-names='{state_names_str}'",
        )
        continue

    default_state = state_names[state_index]

    # Check: no <style> blocks with .not-initial-state
    raw = icon.read_text(encoding="utf-8")
    if "not-initial-state" in raw:
        checker.error(icon, 'contains legacy .not-initial-state (use visibility="hidden" instead)')

    for elem in root.iter():
        tag = element_name(elem)
        if tag in SKIP_TAGS:
            continue
        if tag not in SHAPE_TAGS:
            continue

        elem_states_str = elem.get(f"{GPA}states")
        if elem_states_str is None:
            continue

        elem_states = elem_states_str.split()
        in_default = default_state in elem_states
        has_vis_hidden = elem.get("visibility", "").strip().lower() == "hidden"

        if not in_default and not has_vis_hidden:
            checker.error(
                icon,
                f'{element_label(elem)} has gpa:states="{elem_states_str}" '
                f'(not in default \'{default_state}\') but missing visibility="hidden"',
            )

        if in_default and has_vis_hidden:
            checker.error(
                icon,
                f"{element_label(elem)} is in default state '{default_state}' "
                'but has visibility="hidden"',
            )

checker.exit()
