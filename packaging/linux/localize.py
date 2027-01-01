"""Generate translated freedesktop metadata for Make and Nix installs."""

import sys
import tomllib
from configparser import ConfigParser
from pathlib import Path
from xml.etree import ElementTree as ET

i18n = Path("core/crates/i18n")
languages = tomllib.loads((i18n / "languages.toml").read_text())
labels = tomllib.loads((i18n / "locales/shared.toml").read_text())
labels.update(tomllib.loads(Path(__file__).with_name("desktop.toml").read_text()))
codes = [item["code"] for item in languages["locales"] if item["code"] != languages["default"]]
out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)

desktop = Path("assets/dev.shrimply.Shrimply.desktop")
config = ConfigParser(interpolation=None)
config.optionxform = str
config.read(desktop, encoding="utf-8")
entry = config["Desktop Entry"]
for field in ("GenericName", "Comment", "Keywords"):
    for code in codes:
        entry[f"{field}[{code.replace('-', '_')}]"] = labels[entry[field]][code]
with (out / desktop.name).open("w", encoding="utf-8") as target:
    config.write(target, space_around_delimiters=False)

mime = Path("assets/dev.shrimply.Shrimply-mime.xml")
namespace = "http://www.freedesktop.org/standards/shared-mime-info"
ET.register_namespace("", namespace)
tree = ET.parse(mime)
mime_type = tree.find("mime-type", {"": namespace})
if mime_type is None:
    raise ValueError(f"Missing MIME type in {mime}")
translations = labels[mime_type.findtext("comment", namespaces={"": namespace})]
for index, code in enumerate(codes, start=1):
    comment = ET.Element(f"{{{namespace}}}comment", {"xml:lang": code})
    comment.text = translations[code]
    mime_type.insert(index, comment)
ET.indent(tree)
tree.write(out / mime.name, encoding="utf-8", xml_declaration=True)
