"""Shared Japanese segmentation, imported on first use."""

from importlib import import_module
from threading import Lock
from typing import Any, NamedTuple

# Fugashi 1.5.2 leaves UniDic mapped after Tagger destruction. Own one
# tagger per process, and serialize access to its mutable MeCab state.
_tagger = import_module("fugashi").Tagger()
_lock = Lock()


class Word(NamedTuple):
    surface: str
    feature: Any


def words(text: str) -> list[Word]:
    with _lock:
        # Fugashi reads features lazily from storage reused by the next call.
        return [Word(node.surface, node.feature) for node in _tagger(text)]
