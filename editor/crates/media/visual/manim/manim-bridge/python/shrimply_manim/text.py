"""Translate ManimGL's markup interface to spans for the editor's Rust font engine."""

import json
import os
from pathlib import Path
import subprocess
from functools import lru_cache
from typing import Protocol
import xml.etree.ElementTree as xml


_fonts: set[str] = set()
_weights = {
    "thin": 100, "ultralight": 200, "light": 300, "normal": 400, "medium": 500,
    "semibold": 600, "bold": 700, "ultrabold": 800, "heavy": 900,
}
_aliases = {"color": "foreground", "fgcolor": "foreground", "face": "font_family",
            "size": "font_size", "style": "font_style", "weight": "font_weight"}


def pango_version() -> str:
    # ManimGL gates the line_height markup attribute on this compatibility level.
    return "1.50"


def register_font(path: str) -> bool:
    if not Path(path).is_file():
        return False
    _fonts.add(path)
    return True


def unregister_font(path: str) -> None:
    _fonts.discard(path)


class Alignment(Protocol):
    value: int


@lru_cache(maxsize=1)
def _spans(markup: str) -> list[dict[str, object]]:
    spans: list[dict[str, object]] = []

    def visit(node: xml.Element, parent: dict[str, object]) -> None:
        if node.tag != "span":
            raise ValueError(f"Unsupported Manim tag {node.tag}")
        style = parent.copy()
        for key, value in node.attrib.items():
            key = _aliases.get(key, key)
            if key == "font_weight":
                style["weight"] = int(value) if value.isdigit() else _weights[value.lower()]
            elif key in ("font_size", "font_scale"):
                size = parent["size"]
                assert isinstance(size, float)
                if key == "font_scale":
                    scale = {"subscript": 2 / 3, "superscript": 2 / 3}[value]
                else:
                    scale = {"larger": 1.2, "smaller": 1 / 1.2}.get(value)
                style["size"] = size * scale if scale else float(value) / 1024
            elif key == "baseline_shift" and value in ("subscript", "superscript"):
                style["shift"] = value
            elif key == "underline" and value in ("single", "none"):
                style["underline"] = value == "single"
            elif key == "strikethrough" and value in ("true", "false"):
                style["strike"] = value == "true"
            elif key == "font_features":
                features = []
                for feature in value.split(","):
                    tag, _, setting = feature.strip().partition("=")
                    features.append(f"'{tag}' {int(setting or 1)}")
                style["features"] = ", ".join(features)
            elif key == "font_family":
                style["family"] = value
            elif key == "font_style" and value.lower() in ("normal", "italic", "oblique"):
                style["style"] = value.lower()
            elif key == "foreground":
                style["color"] = value
            elif key == "letter_spacing":
                style["spacing"] = float(value) / 1024
            elif key == "line_height":
                style["line_height"] = float(value)
            else:
                raise ValueError(f"Unsupported Manim text attribute {key}={value!r}")
        if node.text:
            spans.append(dict(style, text=node.text))
        for child in node:
            visit(child, style)
            if child.tail:
                spans.append(dict(style, text=child.tail))

    visit(xml.fromstring(f"<span>{markup}</span>"), dict(
        family="", size=48.0, weight=400, style="normal", color="#000000", features="",
        spacing=0, strike=False, underline=False,
    ))
    return spans


class MarkupUtils:
    @staticmethod
    def validate(text: str) -> str:
        try:
            _spans(text)
        except (xml.ParseError, KeyError, ValueError) as error:
            return str(error)
        return ""

    @staticmethod
    def text2svg(*, text: str, file_name: str, alignment: Alignment, justify: bool,
                 indent: float, pango_width: float, **kwargs: object) -> None:
        request = dict(spans=_spans(text), fonts=sorted(_fonts), indent=indent,
                       alignment=alignment.value, justify=justify,
                       width=pango_width if pango_width >= 0 else None)
        result = subprocess.run(
            [os.environ.get("SHRIMPLY_EXECUTABLE", "shrimply"), "--manim-text"],
            input=json.dumps(request), encoding="utf-8", capture_output=True,
        )
        if result.returncode:
            raise ValueError(result.stderr.strip() or "Could not outline Manim text")
        Path(file_name).write_text(result.stdout, encoding="utf-8")
