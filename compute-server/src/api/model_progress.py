from collections.abc import Callable, Generator
from contextlib import ExitStack, contextmanager
from contextvars import ContextVar
from threading import Lock
import importlib
from typing import Any, cast

from tqdm.auto import tqdm

_report: ContextVar[Callable[[str], None] | None] = ContextVar("progress", default=None)
_hooks = ExitStack()
_lock = Lock()
_users = 0


class StreamedModelProgress(tqdm):
    def display(self, msg: str | None = None, pos: int | None = None) -> None:
        del msg, pos
        if (report := _report.get()) is None or not self.total:
            return
        percent = max(0, min(100, round(self.n * 100 / self.total)))
        desc = self.desc.strip().rstrip(":")
        if self.unit == "B":
            desc = "Preparing model cache" if "reconstruct" in desc.lower() else "Downloading model"
        elif not desc:
            desc = "Loading model"
        if (message := f"{desc} · {percent}%") != getattr(self, "_last_progress", None):
            self._last_progress = message
            report(message)


@contextmanager
def stream_model_progress(report: Callable[[str], None], *, include_diffusers: bool = False) -> Generator[None]:
    # Libraries expose process-wide hooks. Restore them only after the last
    # concurrent loader exits. Callbacks and progress messages stay local.
    global _users
    tf_log = importlib.import_module("transformers.utils.logging")
    snap = importlib.import_module("huggingface_hub._snapshot_download")
    diff = importlib.import_module("diffusers.utils.logging") if include_diffusers else None
    with _lock:
        if not _users:
            previous = tf_log.set_tqdm_hook(lambda _f, a, kw: cast(Any, StreamedModelProgress)(*a, **kw))
            _hooks.callback(tf_log.set_tqdm_hook, previous)
            _hooks.callback(setattr, snap, "hf_tqdm", getattr(snap, "hf_tqdm"))
            setattr(snap, "hf_tqdm", StreamedModelProgress)
        if diff is not None and diff.tqdm_lib.tqdm is not StreamedModelProgress:
            _hooks.callback(setattr, diff.tqdm_lib, "tqdm", diff.tqdm_lib.tqdm)
            diff.tqdm_lib.tqdm = StreamedModelProgress
        _users += 1
    token = _report.set(report)
    try:
        yield
    finally:
        _report.reset(token)
        with _lock:
            _users -= 1
            if not _users:
                _hooks.close()
