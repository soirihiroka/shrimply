from collections.abc import Callable
import logging
from typing import Any

from huggingface_hub import snapshot_download
import numpy as np
import torch
from transformers import ParakeetForTDT, ParakeetProcessor
from transformers.models.qwen3_asr.modeling_qwen3_asr import (
    Qwen3ASRForConditionalGeneration, Qwen3ASRForTokenClassification,
)
from transformers.models.qwen3_asr.processing_qwen3_asr import Qwen3ASRProcessor
from transformers.models.whisper.modeling_whisper import WhisperForConditionalGeneration
from transformers.models.whisper.processing_whisper import WhisperProcessor

import env
from api import gpu
from api.model_progress import StreamedModelProgress, stream_model_progress
from api.resource import ModelWorker, run_worker_loop
from api.stt.protocol import (
    ModelId, PARAKEET_MODEL_ID, ProgressEvent, QWEN_ALIGNER_ID, QWEN_MODEL_ID, ResultEvent, SAMPLE_RATE,
    Segment, Transcription, WHISPER_MODEL_IDS, WorkerState,
)

logger = logging.getLogger("shrimply.stt_worker")
MODEL_FILE_PATTERNS = ["*.json", "*.safetensors", "*.txt", "*.model", "*.jinja", "*.tiktoken"]
QWEN_MAX_ALIGNMENT_SAMPLES = SAMPLE_RATE * 60 * 5
QWEN_ALIGNMENT_LANGUAGES = frozenset(("Chinese", "English", "Cantonese", "French", "German", "Italian", "Portuguese", "Russian", "Spanish"))
type Transcriber = Callable[[np.ndarray], Transcription]


def _finalize_segments(segments: list[Segment], fallback_text: str, total_frames: int) -> Transcription:
    if not segments and (stripped := fallback_text.strip()):
        segments.append(Segment(start_frame=0, end_frame=total_frames, text=stripped))
    if segments:
        segments[0].start_frame, segments[-1].end_frame = 0, total_frames
    return Transcription(segments=segments)


def _field(obj: Any, key: str) -> Any:
    return obj[key] if isinstance(obj, dict) else getattr(obj, key)


def transcribe_parakeet(processor: ParakeetProcessor, model: Any, samples: np.ndarray) -> Transcription:
    inputs = processor(samples, sampling_rate=SAMPLE_RATE)
    if env.INFERENCE_BACKEND == "native":
        # The feature extractor pads the final partial STFT frame. Trim it once
        # so every strided layer uses the valid extent without a padding mask.
        frames = int(inputs["attention_mask"].sum())
        features = inputs["input_features"][0, :frames].numpy().tobytes()
        tokens, steps = model.transcribe(features)
        sequences, durations = torch.tensor([tokens]), torch.tensor([steps])
    else:
        enc_frames = model.encoder._get_subsampling_output_length(torch.tensor([inputs["input_features"].shape[1]], device=model.device)).item()
        inputs.to(model.device, dtype=model.dtype)
        with torch.inference_mode():
            output = model.generate(**inputs, max_new_tokens=model.max_symbols_per_step * enc_frames, return_dict_in_generate=True)
        sequences, durations = output.sequences, output.durations
    decoded, timestamps = processor.decode(sequences, durations=durations, skip_special_tokens=True)
    text = decoded[0] if isinstance(decoded, list) else decoded
    segments: list[Segment] = []
    seg_text, seg_start, seg_end = "", 0, 0

    def flush() -> None:
        nonlocal seg_text
        start = min(max(seg_start, 0), samples.size)
        end = min(max(seg_end, start), samples.size)
        if (stripped := seg_text.strip()) and end > start:
            segments.append(Segment(start_frame=start, end_frame=end, text=stripped))
        seg_text = ""

    for ts in (timestamps[0] if timestamps else ()):
        if not (tok := str(_field(ts, "token"))):
            continue
        if not seg_text:
            seg_start = round(float(_field(ts, "start")) * SAMPLE_RATE)
        seg_text += tok
        seg_end = round(float(_field(ts, "end")) * SAMPLE_RATE)
        if any(sep in tok for sep in ".?!"):
            flush()
    flush()
    return _finalize_segments(segments, text, samples.size)


def transcribe_whisper(processor: WhisperProcessor, model: Any, samples: np.ndarray) -> Transcription:
    if not samples.any():
        return Transcription(segments=[])
    inputs = processor(samples, sampling_rate=SAMPLE_RATE, return_tensors="pt", truncation=False, padding="max_length", return_attention_mask=True)
    generated = None
    if env.INFERENCE_BACKEND == "native":
        features = inputs.input_features[0].T.contiguous().numpy().tobytes()
        intervals = model.transcribe(features)
    else:
        inputs.to(model.device, dtype=model.dtype)
        with torch.inference_mode():
            generated = model.generate(**inputs, return_timestamps=True, return_segments=True)
        intervals = [
            (round(float(_field(item, "start")) * SAMPLE_RATE), round(float(_field(item, "end")) * SAMPLE_RATE), _field(item, "tokens"))
            for item in _field(generated, "segments")[0]
        ]
    # Short clips occupy a padded 30-second window. Discard timestamps in padding.
    segments = [
        Segment(start_frame=start, end_frame=min(end, samples.size), text=text)
        for start, end, tokens in intervals
        if start < samples.size and (text := processor.decode(tokens, skip_special_tokens=True).strip())
    ]
    fallback = processor.batch_decode(_field(generated, "sequences"), skip_special_tokens=True)[0] if generated is not None and not intervals else ""
    return _finalize_segments(segments, fallback, samples.size)


def transcribe_qwen(
    processor: Qwen3ASRProcessor, model: Any,
    aligner_processor: Qwen3ASRProcessor, aligner: Any,
    samples: np.ndarray, progress: Callable[[str, WorkerState], None],
) -> Transcription:
    if samples.size > QWEN_MAX_ALIGNMENT_SAMPLES:
        raise ValueError("Qwen transcription chunks must be at most five minutes")
    inputs = processor.apply_transcription_request(samples)
    if env.INFERENCE_BACKEND == "native":
        tokens = model.generate(inputs["input_features"].numpy().tobytes(), inputs["input_ids"][0].tolist())
        result = torch.tensor([tokens])
    else:
        inputs.to(model.device, dtype=model.dtype)
        with torch.inference_mode():
            output_ids = gpu.generate_token_ids(model, **inputs, max_new_tokens=1024)
        result = output_ids[:, inputs["input_ids"].shape[1] :]
    decoded_out = processor.decode(result, return_format="parsed")
    if not isinstance(decoded_out, list) or not decoded_out:
        raise TypeError("Qwen returned an invalid transcription")
    lang, text = _field(decoded_out[0], "language"), str(_field(decoded_out[0], "transcription")).strip()
    if not text:
        return Transcription(segments=[])
    if lang not in QWEN_ALIGNMENT_LANGUAGES:
        logger.warning("No bundled alignment tokenizer for detected language=%s", lang)
        return _finalize_segments([], text, samples.size)
    progress("Aligning words...", "transcribing")
    a_in, word_lists = aligner_processor.prepare_forced_aligner_inputs(samples, text, language=lang)
    if env.INFERENCE_BACKEND == "native":
        from transformers.models.qwen3_asr.processing_qwen3_asr import _fix_timestamps

        # Keep the same monotonic timestamp repair as the Transformers processor.
        ticks = aligner.align(a_in["input_features"].numpy().tobytes(), a_in["input_ids"][0].tolist())
        times = _fix_timestamps(np.asarray(ticks, dtype=np.float32) * aligner_processor.timestamp_segment_time)
        words = [
            {"text": word, "start_time": round(start / 1000, 3), "end_time": round(end / 1000, 3)}
            for word, start, end in zip(word_lists[0], times[::2], times[1::2], strict=True)
        ]
    else:
        a_in.to(aligner.device, dtype=aligner.dtype)
        with torch.inference_mode():
            logits = aligner(**a_in).logits
        words = aligner_processor.decode_forced_alignment(
            logits=logits, input_ids=a_in["input_ids"], word_lists=word_lists, timestamp_token_id=aligner.config.timestamp_token_id,
        )[0]
    if not words:
        return _finalize_segments([], text, samples.size)
    sep = "" if lang in ("Chinese", "Cantonese") else " "
    segments: list[Segment] = []
    seg_words: list[str] = []
    seg_start = seg_end = float(_field(words[0], "start_time"))
    for w in words:
        w_start, w_end = float(_field(w, "start_time")), float(_field(w, "end_time"))
        if seg_words and w_end - seg_start > 5:
            segments.append(Segment(start_frame=round(seg_start * SAMPLE_RATE), end_frame=round(seg_end * SAMPLE_RATE), text=sep.join(seg_words)))
            seg_words, seg_start = [], w_start
        seg_words.append(str(_field(w, "text")))
        seg_end = w_end
    segments.append(Segment(start_frame=round(seg_start * SAMPLE_RATE), end_frame=round(seg_end * SAMPLE_RATE), text=sep.join(seg_words)))
    return _finalize_segments(segments, text, samples.size)


def _download(repo_id: str) -> str:
    logger.info("Resolving model files for %s", repo_id)
    return snapshot_download(
        repo_id, allow_patterns=MODEL_FILE_PATTERNS, ignore_patterns=["*.fp32.safetensors"],
        max_workers=1, tqdm_class=StreamedModelProgress,
    )


def _load_pair(proc_cls: Any, model_cls: Any, path: str, dtype: torch.dtype, device: torch.device, progress: Callable[[str, WorkerState], None], *, native: str) -> tuple[Any, Any]:
    proc = proc_cls.from_pretrained(path)
    progress("Loading weights...", "loading")
    if env.INFERENCE_BACKEND == "native":
        return proc, gpu.native_factory(native, device, dtype)(path=path)
    model = model_cls.from_pretrained(path, dtype=dtype)
    progress("Moving to device...", "loading")
    model.to(device).eval()
    return proc, model


def load_transcriber(model_id: ModelId, device: torch.device, progress: Callable[[str, WorkerState], None]) -> Transcriber:
    dtype = gpu.inference_dtype(device)
    progress("Checking model...", "loading")
    with stream_model_progress(lambda msg: progress(msg, "loading")):
        path = _download(model_id)
        progress("Loading processor...", "loading")
        logger.info("Loading processor from %s", path)
        if model_id == PARAKEET_MODEL_ID:
            proc, model = _load_pair(ParakeetProcessor, ParakeetForTDT, path, dtype, device, progress, native="Parakeet")
            # Older checkpoints omit this and recompute the entire vocabulary for every timestamp.
            proc.decoder_type = "tdt"
            return lambda samples: transcribe_parakeet(proc, model, samples)
        if model_id in WHISPER_MODEL_IDS:
            proc, model = _load_pair(WhisperProcessor, WhisperForConditionalGeneration, path, dtype, device, progress, native="Whisper")
            return lambda samples: transcribe_whisper(proc, model, samples)
        if model_id == QWEN_MODEL_ID:
            q_proc, q_model = _load_pair(Qwen3ASRProcessor, Qwen3ASRForConditionalGeneration, path, dtype, device, progress, native="QwenAsr")
            progress("Checking aligner...", "loading")
            a_path = _download(QWEN_ALIGNER_ID)
            progress("Loading aligner...", "loading")
            a_proc, aligner = _load_pair(Qwen3ASRProcessor, Qwen3ASRForTokenClassification, a_path, dtype, device, progress, native="QwenAsr")
            return lambda samples: transcribe_qwen(q_proc, q_model, a_proc, aligner, samples, progress)
    raise ValueError(f"Unsupported speech-to-text model: {model_id}")


def run(worker: ModelWorker, model_id: ModelId, device_name: str) -> None:
    device = torch.device(device_name)

    def init(send):
        def progress(msg: str, st: WorkerState) -> None: send(ProgressEvent(message=msg, model=model_id, state=st))
        logger.info("Initializing model=%s device=%s", model_id, device)
        progress("Runtime ready", "loading")
        transcribe = load_transcriber(model_id, device, progress)
        progress("Model ready", "ready")
        logger.info("Model is ready model=%s", model_id)
        return transcribe, progress

    def handle(samples: np.ndarray, state, send) -> ResultEvent:
        transcribe, progress = state
        logger.info("Transcribing %d samples", samples.size)
        progress("Transcribing...", "transcribing")
        return ResultEvent(result=transcribe(samples))

    run_worker_loop(
        worker, device_name, worker_logger=logger, label="Speech-to-text",
        init=init, handle=handle, error_code="transcription_failed",
    )
