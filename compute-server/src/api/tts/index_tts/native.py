"""CUDA IndexTTS worker. The extension owns all inference and caches."""
from collections.abc import Callable
from fractions import Fraction
import gc
import json
import logging
import os
from pathlib import Path

from huggingface_hub.constants import HF_HOME
import numpy as np
import torch

from api import gpu, resource
from api.media import AudioUpload, decode_audio, encode_wav
from api.tts.catalog import INDEX_REFERENCE_RATE, INDEX_REFERENCE_SECONDS
from api.tts.protocol import (
    ModelId, Precision, ProgressEvent, Rational, ResultEvent, Speech,
)
from api.tts.requests import AudioEmotion, IndexTts2Request, SpeechJob
from . import IndexVersion, MODEL_VERSIONS


def asset_path(version: IndexVersion = "2.5") -> Path:
    if version == "2.0":
        return Path(HF_HOME) / "index-tts-2.0"
    return Path(os.environ.get("SHRIMPLY_INDEXTTS25_ASSETS", Path(HF_HOME) / "index-tts-2.5"))


def assets_ready(root: Path) -> bool:
    try:
        revision = (root / "current").read_text()
        if len(revision) != 64 or not all(c in "0123456789abcdef" for c in revision):
            return False
        directory = root / revision
        manifest = json.loads((directory / "manifest.json").read_bytes())
        if manifest["version"] != 1:
            return False
        if "files" in manifest:
            files = manifest["files"]
            if not isinstance(files, dict) or not files:
                return False
            return all((directory / name).stat().st_size == size for name, size in files.items())
        return all((directory / name).exists() for name in (
            "model.safetensors", "bpe.json", "libmecab.so", "dicdir", "emotion-model.safetensors",
            "emotion-tokenizer.json", "en.json", "zh.json", "en.tag", "zh.tag", "es.tag", "en.verbalize", "zh.verbalize", "es.verbalize",
        ))
    except (OSError, KeyError, ValueError, TypeError):
        return False


def _prepare(root: Path, report: Callable[[str], None], version: IndexVersion) -> None:
    import fcntl
    from api.model_progress import stream_model_progress

    root.mkdir(parents=True, exist_ok=True)
    report(f"Preparing native IndexTTS {version} assets…")
    with (root / "prepare.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if not assets_ready(root):
            from .prepare_native import export
            with stream_model_progress(report):
                export(root, version)
            gc.collect()


def load(device: torch.device, dtype: torch.dtype, report: Callable[[str], None] = logging.info, *, version: IndexVersion = "2.5"):
    load_model = gpu.native_factory("IndexTts25", device, dtype)
    root = asset_path(version)
    if not assets_ready(root):
        _prepare(root, report, version)
    report(f"Loading IndexTTS {version}…")
    engine = load_model(root=root)
    if version == "2.0":
        from .text import TextTokenizer
        directory = root / (root / "current").read_text()
        tokenizer = TextTokenizer(directory / "bpe.model", root / "normalizer")
        return engine, tokenizer
    return engine


def _pcm(audio: AudioUpload) -> bytes:
    return decode_audio(audio, sample_rate=INDEX_REFERENCE_RATE, maximum_seconds=INDEX_REFERENCE_SECONDS)[1].astype("<f4", copy=False).tobytes()


def generate(model, req: IndexTts2Request, noise: bytes | None = None):
    config = req.model_dump(mode="json", exclude={"voice": True, "emotion": {"audio"}})
    if req.model == "IndexTeam/IndexTTS-2":
        from .text import GlossaryTerm
        model, tokenizer = model
        terms = [GlossaryTerm(e.term, e.chinese, e.english) for e in req.glossary]
        config["segments"] = tokenizer.segments(req.text, terms, req.max_text_tokens_per_segment)
    emotion = _pcm(req.emotion.audio) if isinstance(req.emotion, AudioEmotion) else None
    raw, rate, num, den, tokens = model.synthesize(json.dumps(config), _pcm(req.voice), emotion, noise)
    return np.frombuffer(raw, dtype="<f4"), rate, Fraction(num, den), tokens


def run(worker: resource.ModelWorker, model_id: ModelId, device_name: str, precision: Precision) -> None:
    def init(send):
        def report(message: str) -> None:
            send(ProgressEvent(message=message, model=model_id, state="loading"))
        model = load(torch.device(device_name), gpu.inference_dtype(device_name, precision), report, version=MODEL_VERSIONS[model_id])
        send(ProgressEvent(message="Model ready", model=model_id, state="ready"))
        return model

    def handle(speech_job: SpeechJob, model, send) -> ResultEvent:
        req = speech_job.for_worker(model_id, precision)
        if not isinstance(req, IndexTts2Request):
            raise ValueError("Request does not match the native worker")
        send(ProgressEvent(message="Generating…", model=model_id, state="generating"))
        samples, rate, speed, _ = generate(model, req)
        return ResultEvent(result=Speech(wav=encode_wav(samples, rate), speed_factor=Rational(
            numerator=speed.numerator, denominator=speed.denominator,
        )))

    resource.run_worker_loop(
        worker, device_name, worker_logger=logging.getLogger("shrimply.tts_worker"), label="Text-to-speech",
        init=init, handle=handle, error_code="generation_failed", sanitize_errors=True,
    )
