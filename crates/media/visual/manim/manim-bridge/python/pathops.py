"""The path pen used by the bundled Manim's Boolean mobjects."""

from __future__ import annotations

from collections.abc import Callable, Iterator, Sequence
from enum import Enum, auto
from typing import Literal


type Point = tuple[float, float]
type Cubic = tuple[Point, Point, Point]
type Contour = tuple[Point, Sequence[Cubic]]
type Operation = Literal["union", "difference", "intersection", "xor"]
type Evaluate = Callable[
    [Operation, Sequence[Sequence[Contour]], int], Sequence[Contour]
]

_evaluate: Evaluate | None = None


def set_evaluator(evaluate: Evaluate) -> None:
    global _evaluate
    _evaluate = evaluate


class PathVerb(Enum):
    MOVE = auto()
    LINE = auto()
    QUAD = auto()
    CUBIC = auto()
    CLOSE = auto()


class Path:
    def __init__(self) -> None:
        self._contours: list[tuple[Point, list[Cubic]]] = []

    def getPen(self) -> Path:
        return self

    def __iter__(self) -> Iterator[tuple[PathVerb, tuple[Point, ...]]]:
        for start, curves in self._contours:
            yield PathVerb.MOVE, (start,)
            for curve in curves:
                yield PathVerb.CUBIC, curve
            yield PathVerb.CLOSE, ()

    def _current_point(self) -> Point:
        start, curves = self._contours[-1]
        return curves[-1][2] if curves else start

    def moveTo(self, x: float, y: float) -> None:
        self._contours.append(((float(x), float(y)), []))

    def lineTo(self, x: float, y: float) -> None:
        x, y = float(x), float(y)
        x0, y0 = self._current_point()
        self.cubicTo(
            (2 * x0 + x) / 3,
            (2 * y0 + y) / 3,
            (x0 + 2 * x) / 3,
            (y0 + 2 * y) / 3,
            x,
            y,
        )

    def quadTo(self, x1: float, y1: float, x: float, y: float) -> None:
        x1, y1, x, y = float(x1), float(y1), float(x), float(y)
        x0, y0 = self._current_point()
        self.cubicTo(
            (x0 + 2 * x1) / 3,
            (y0 + 2 * y1) / 3,
            (x + 2 * x1) / 3,
            (y + 2 * y1) / 3,
            x,
            y,
        )

    def cubicTo(
        self, x1: float, y1: float, x2: float, y2: float, x: float, y: float
    ) -> None:
        self._contours[-1][1].append(
            ((float(x1), float(y1)), (float(x2), float(y2)), (float(x), float(y)))
        )

    def close(self) -> None:
        start, _ = self._contours[-1]
        if self._current_point() != start:
            self.lineTo(*start)


def _apply(
    operation: Operation,
    left: Sequence[Path],
    right: Sequence[Path],
    out: Path,
) -> None:
    if _evaluate is None:
        raise RuntimeError("Manim Boolean mobjects require the Shrimply worker")
    paths = [path._contours for path in (*left, *right)]
    out._contours.extend(
        (start, list(curves)) for start, curves in _evaluate(operation, paths, len(left))
    )


def union(subject: Sequence[Path], out: Path) -> None:
    _apply("union", subject, (), out)


def difference(subject: Sequence[Path], clip: Sequence[Path], out: Path) -> None:
    _apply("difference", subject, clip, out)


def intersection(subject: Sequence[Path], clip: Sequence[Path], out: Path) -> None:
    _apply("intersection", subject, clip, out)


def xor(subject: Sequence[Path], clip: Sequence[Path], out: Path) -> None:
    _apply("xor", subject, clip, out)
