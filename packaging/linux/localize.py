"""Generate translated freedesktop metadata for Make and Nix installs."""

import sys
import tomllib
from html import escape
from pathlib import Path

i18n = Path("core/crates/i18n")
languages = tomllib.loads((i18n / "languages.toml").read_text())
labels = tomllib.loads((i18n / "locales/shared.toml").read_text())
labels.update(tomllib.loads(Path(__file__).with_name("desktop.toml").read_text()))
codes = [item["code"] for item in languages["locales"] if item["code"] != languages["default"]]
out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)

desktop = Path("assets/dev.shrimply.Shrimply.desktop")
lines = []
for line in desktop.read_text().splitlines():
    lines.append(line)
    field, _, key = line.partition("=")
    if field in ("GenericName", "Comment", "Keywords"):
        for code in codes:
            lines.append(f"{field}[{code.replace('-', '_')}]={labels[key][code]}")
(out / desktop.name).write_text("\n".join(lines) + "\n")

mime = Path("assets/dev.shrimply.Shrimply-mime.xml")
comments = "".join(
    f'\n    <comment xml:lang="{code}">{escape(labels["Shrimply Project"][code])}</comment>'
    for code in codes
)
(out / mime.name).write_text(mime.read_text().replace("</comment>", "</comment>" + comments))
