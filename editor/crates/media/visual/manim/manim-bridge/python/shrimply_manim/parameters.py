"""Editor-reflected parameters for Shrimply Manim scenes."""

from __future__ import annotations

import math
from collections.abc import Callable, Sequence
from fractions import Fraction
from typing import TypeGuard

from shrimply_manim import adw
from shrimply_manim.worker_types import Message, MessageValue, ParameterOverrides


_overrides: ParameterOverrides | None = None
_parameters: list[Message] = []
_keys: set[str] = set()
_render_is_current = True


def begin(overrides: ParameterOverrides | None = None) -> None:
    global _overrides, _parameters, _keys, _render_is_current
    _overrides = {} if overrides is None else overrides
    _parameters = []
    _keys = set()
    _render_is_current = True


def finish() -> tuple[list[Message], bool]:
    global _overrides
    reflected = _parameters
    _overrides = None
    return reflected, _render_is_current


def cancel() -> None:
    global _overrides
    _overrides = None


def _is_int(value: object) -> TypeGuard[int]:
    return isinstance(value, int) and not isinstance(value, bool)


def _identity(kind: str, key: str | None, label: str | None) -> tuple[str, str]:
    ordinal = len(_parameters) + 1
    resolved_key = key or f"parameter-{ordinal}"
    resolved_label = label or key or f"{kind.title()} {ordinal}"
    if resolved_key in _keys:
        raise ValueError(f"duplicate Manim parameter key {resolved_key!r}")
    _keys.add(resolved_key)
    return resolved_key, resolved_label


def _record(
    key: str,
    label: str,
    kind: str,
    default: MessageValue,
    value: MessageValue,
    control: Message,
) -> None:
    _parameters.append(
        {
            "key": key,
            "label": label,
            "default": {"kind": kind, "value": default},
            "value": {"kind": kind, "value": value},
            "control": control,
        }
    )


def _reflect[Value: MessageValue](
    kind: str,
    default: Value,
    control: Message,
    key: str | None,
    label: str | None,
    valid_override: Callable[[MessageValue], TypeGuard[Value]],
    *,
    missing_invalidates: bool = True,
) -> Value:
    global _render_is_current
    if _overrides is None:
        return default
    resolved_key, resolved_label = _identity(kind, key, label)
    override = _overrides.get(resolved_key)
    value = default
    if override is None:
        if missing_invalidates:
            _render_is_current = False
    elif isinstance(override, dict) and override.get("kind") == kind:
        candidate = override.get("value")
        if valid_override(candidate):
            value = candidate
        else:
            _render_is_current = False
    else:
        _render_is_current = False
    _record(resolved_key, resolved_label, kind, default, value, control)
    return value


def _check_bounds(name: str, default: float, lo: float | None, hi: float | None, step: float) -> None:
    if step <= 0:
        raise ValueError(f"{name} step must be positive")
    if lo is not None and hi is not None and lo > hi:
        raise ValueError(f"{name} min must not exceed max")
    if lo is not None and default < lo or hi is not None and default > hi:
        raise ValueError(f"{name} default is outside its range")


def use_int(
    default: int = 0,
    *,
    min: int | None = None,
    max: int | None = None,
    step: int = 1,
    key: str | None = None,
    label: str | None = None,
) -> int:
    """Return an integer exposed as a numeric editor control."""
    if not _is_int(default):
        raise TypeError("use_int default must be an int")
    if min is not None and not _is_int(min):
        raise TypeError("use_int min must be an int or None")
    if max is not None and not _is_int(max):
        raise TypeError("use_int max must be an int or None")
    if not _is_int(step):
        raise ValueError("use_int step must be a positive int")
    _check_bounds("use_int", default, min, max, step)

    def valid(value: MessageValue) -> TypeGuard[int]:
        return _is_int(value) and (min is None or value >= min) and (max is None or value <= max)

    return _reflect(
        "integer",
        default,
        {"kind": "number", "minimum": min, "maximum": max, "step": step, "integer": True},
        key,
        label,
        valid,
    )


def use_float(
    default: float = 0.0,
    *,
    min: float | None = None,
    max: float | None = None,
    step: float = 0.1,
    key: str | None = None,
    label: str | None = None,
) -> float:
    """Return a float exposed as a numeric editor control."""
    default = _finite_float(default, "default")
    minimum = None if min is None else _finite_float(min, "min")
    maximum = None if max is None else _finite_float(max, "max")
    step = _finite_float(step, "step")
    _check_bounds("use_float", default, minimum, maximum, step)

    def valid(value: MessageValue) -> TypeGuard[float]:
        return (
            isinstance(value, float)
            and math.isfinite(value)
            and (minimum is None or value >= minimum)
            and (maximum is None or value <= maximum)
        )

    return float(
        _reflect(
            "float",
            default,
            {"kind": "number", "minimum": minimum, "maximum": maximum, "step": step, "integer": False},
            key,
            label,
            valid,
        )
    )


def use_fraction(
    default: Fraction = Fraction(0),
    *,
    key: str | None = None,
    label: str | None = None,
) -> Fraction:
    """Return an exact fraction exposed as a decimal editor control."""
    global _render_is_current
    if not isinstance(default, Fraction):
        raise TypeError("use_fraction default must be a fractions.Fraction")
    if _overrides is None:
        return default

    def encoded(value: Fraction) -> dict[str, int]:
        return {"numerator": value.numerator, "denominator": value.denominator}

    resolved_key, resolved_label = _identity("fraction", key, label)
    override = _overrides.get(resolved_key)
    value = default
    if isinstance(override, dict):
        kind, raw = override.get("kind"), override.get("value")
        if kind == "fraction" and isinstance(raw, dict) and set(raw) == {"numerator", "denominator"}:
            num, den = raw["numerator"], raw["denominator"]
            if _is_int(num) and _is_int(den) and den != 0:
                value = Fraction(num, den)
                if raw != encoded(value):
                    _render_is_current = False
            else:
                _render_is_current = False
        elif kind == "float" and isinstance(raw, (int, float)) and not isinstance(raw, bool) and math.isfinite(raw):
            value = Fraction(str(raw))
            _render_is_current = False
        elif kind == "integer" and _is_int(raw):
            value = Fraction(raw)
            _render_is_current = False
        else:
            _render_is_current = False
    else:
        _render_is_current = False

    _record(resolved_key, resolved_label, "fraction", encoded(default), encoded(value), {"kind": "fraction"})
    return value


def use_color(
    default: str = "blue3",
    *,
    key: str | None = None,
    label: str | None = None,
) -> str:
    """Return an RGB hex color exposed as an editor color picker."""
    color = _color(default)

    def valid(value: MessageValue) -> TypeGuard[dict[str, int]]:
        return (
            isinstance(value, dict)
            and set(value) == {"r", "g", "b", "a"}
            and all(isinstance(ch, int) and 0 <= ch <= 255 for ch in value.values())
        )

    rgba = _reflect("color", _rgba(color), {"kind": "color", "alpha": False}, key, label, valid)
    return f"#{rgba['r']:02x}{rgba['g']:02x}{rgba['b']:02x}"


def use_option(
    options: Sequence[str],
    default: str | None = None,
    *,
    key: str | None = None,
    label: str | None = None,
) -> str:
    """Return one string from a reflected list of options."""
    values = list(options)
    if not values or any(not isinstance(v, str) for v in values):
        raise ValueError("use_option options must be a nonempty sequence of strings")
    if len(set(values)) != len(values):
        raise ValueError("use_option options must be unique")
    default = values[0] if default is None else default
    if default not in values:
        raise ValueError("use_option default must be one of its options")

    def valid(value: MessageValue) -> TypeGuard[str]:
        return isinstance(value, str) and value in values

    return _reflect(
        "option",
        default,
        {"kind": "selector", "options": [[v, v] for v in values]},
        key,
        label,
        valid,
    )


def reflect_anti_aliasing(default: int) -> int:
    """Reflect Manim's camera sample count as the editor anti-aliasing control."""
    if not _is_int(default):
        raise TypeError("Manim camera samples must be an int")
    default = 0 if default in (0, 1) else default
    if default not in (0, 2, 4, 8, 16):
        raise ValueError("Manim camera samples must be 0, 1, 2, 4, 8, or 16")

    def valid(value: MessageValue) -> TypeGuard[int]:
        return _is_int(value) and value in (0, 2, 4, 8, 16)

    return _reflect(
        "integer",
        default,
        {
            "kind": "selector",
            "options": [
                ["0", "Off"],
                ["2", "2× MSAA"],
                ["4", "4× MSAA"],
                ["8", "8× MSAA"],
                ["16", "16× MSAA"],
            ],
        },
        "shrimply-anti-aliasing",
        "Anti-aliasing",
        valid,
        missing_invalidates=False,
    )


def use_bool(default: bool = False, *, key: str | None = None, label: str | None = None) -> bool:
    """Return a boolean exposed as an editor switch."""
    if not isinstance(default, bool):
        raise TypeError("use_bool default must be a bool")
    return _reflect("boolean", default, {"kind": "boolean"}, key, label, _is_bool)


def use_string(default: str = "", *, key: str | None = None, label: str | None = None) -> str:
    """Return a string exposed as an editor text field."""
    if not isinstance(default, str):
        raise TypeError("use_string default must be a string")
    return _reflect("string", default, {"kind": "text"}, key, label, _is_string)


def _finite_float(value: float, name: str) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise TypeError(f"use_float {name} must be a number")
    value = float(value)
    if not math.isfinite(value):
        raise ValueError(f"use_float {name} must be finite")
    return value


def _color(value: str) -> str:
    if not isinstance(value, str):
        raise TypeError("use_color default must be a string")
    color = adw.PALETTE.get(value.replace("_", "").replace("-", "").upper(), value)
    if len(color) != 7 or not color.startswith("#"):
        raise ValueError(f"unknown color {value!r}")
    try:
        int(color[1:], 16)
    except ValueError as error:
        raise ValueError(f"invalid color {value!r}") from error
    return color.lower()


def _rgba(color: str) -> dict[str, int]:
    return {"r": int(color[1:3], 16), "g": int(color[3:5], 16), "b": int(color[5:7], 16), "a": 255}


def _is_bool(value: MessageValue) -> TypeGuard[bool]:
    return isinstance(value, bool)


def _is_string(value: MessageValue) -> TypeGuard[str]:
    return isinstance(value, str)
