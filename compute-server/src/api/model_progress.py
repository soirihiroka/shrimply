from collections.abc import Callable, Generator
from contextlib import contextmanager
import importlib
from typing import cast

from tqdm.auto import tqdm

_report_progress: Callable[[str], None] | None = None
_last_progress: str | None = None


class StreamedModelProgress(tqdm):
    def display(self, msg: str | None = None, pos: int | None = None) -> None:
        del msg, pos
        global _last_progress
        if _report_progress is None or not self.total:
            return
        percent = max(0, min(100, round(self.n * 100 / self.total)))
        desc = self.desc.strip().rstrip(":")
        if self.unit == "B":
            desc = "Preparing model cache" if "reconstruct" in desc.lower() else "Downloading model"
        elif not desc:
            desc = "Loading model"
        message = f"{desc} · {percent}%"
        if message != _last_progress:
            _last_progress = message
            _report_progress(message)


def _transformers_progress(
    _factory: Callable[..., object], args: tuple[object, ...], kwargs: dict[str, object]
) -> StreamedModelProgress:
    return cast(Callable[..., StreamedModelProgress], StreamedModelProgress)(*args, **kwargs)


@contextmanager
def stream_model_progress(
    report: Callable[[str], None], *, include_diffusers: bool = False
) -> Generator[None]:
    global _last_progress, _report_progress
    prev_report, prev_progress = _report_progress, _last_progress
    _report_progress, _last_progress = report, None
    tf_log = importlib.import_module("transformers.utils.logging")
    prev_tf = tf_log.set_tqdm_hook(_transformers_progress)
    snap = importlib.import_module("huggingface_hub._snapshot_download")
    prev_snap = getattr(snap, "hf_tqdm")
    setattr(snap, "hf_tqdm", StreamedModelProgress)
    diff_log = importlib.import_module("diffusers.utils.logging") if include_diffusers else None
    prev_diff = diff_log.tqdm_lib.tqdm if diff_log is not None else None
    if diff_log is not None:
        diff_log.tqdm_lib.tqdm = StreamedModelProgress
    try:
        yield
    finally:
        if diff_log is not None:
            diff_log.tqdm_lib.tqdm = prev_diff
        setattr(snap, "hf_tqdm", prev_snap)
        tf_log.set_tqdm_hook(prev_tf)
        _report_progress, _last_progress = prev_report, prev_progress
