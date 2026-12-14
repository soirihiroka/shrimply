"""Shrimply's Manim integration."""

import sys

from shrimply_manim import text

# ManimGL imports this interface before the scene is loaded.
sys.modules["manimpango"] = text

from shrimply_manim.parameters import (
    use_bool,
    use_color,
    use_float,
    use_fraction,
    use_int,
    use_option,
    use_string,
)

__all__ = [
    "use_bool",
    "use_color",
    "use_float",
    "use_fraction",
    "use_int",
    "use_option",
    "use_string",
]
