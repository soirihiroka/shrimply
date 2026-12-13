from collections.abc import Callable
import logging
from multiprocessing.connection import Connection
import os

from huggingface_hub import snapshot_download
import numpy as np
from pydantic import BaseModel, ConfigDict
import torch
from tqdm.auto import tqdm
from transformers import ParakeetForTDT, ParakeetProcessor
from transformers.models.qwen3_asr.modeling_qwen3_asr import (
    Qwen3ASRForConditionalGeneration,
    Qwen3ASRForTokenClassification,
)
from transformers.models.qwen3_asr.processing_qwen3_asr import Qwen3ASRProcessor
from transformers.models.whisper.modeling_whisper import WhisperForConditionalGeneration
from transformers.models.whisper.processing_whisper import WhisperProcessor

from api import gpu
from api.stt.protocol import (
    ErrorEvent,
    ModelId,
    ProgressEvent,
    ResultEvent,
    SAMPLE_RATE,
    Segment,
    Transcription,
    WorkerEvent,
    WorkerState,
    encode_event,
)

logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(name)s: %(message)s")
logger = logging.getLogger("shrimply.stt_worker")

QWEN_MODEL_ID: ModelId = "Qwen/Qwen3-ASR-0.6B-hf"
QWEN_ALIGNER_ID = "Qwen/Qwen3-ForcedAligner-0.6B-hf"
PARAKEET_MODEL_ID: ModelId = "nvidia/parakeet-tdt-0.6b-v3"
WHISPER_MODEL_IDS: tuple[ModelId, ...] = (
    "openai/whisper-large-v3-turbo", "openai/whisper-small", "distil-whisper/distil-large-v3",
)
MODEL_FILE_PATTERNS = ["*.json", "*.safetensors", "*.txt", "*.model", "*.jinja", "*.tiktoken"]
QWEN_MAX_ALIGNMENT_SAMPLES = SAMPLE_RATE * 60 * 5
QWEN_ALIGNMENT_LANGUAGES = frozenset(("Chinese", "English", "Cantonese", "French", "German", "Italian", "Portuguese", "Russian", "Spanish"))
response_connection: Connection | None = None
active_model_id: ModelId | None = None
type Transcriber = Callable[[bytes], Transcription]


class Timestamp(BaseModel):
    token: str
    start: float
    end: float


class AlignedWord(BaseModel):
    text: str
    start_time: float
    end_time: float


class QwenTranscription(BaseModel):
    language: str | None
    transcription: str


class WhisperSegment(BaseModel):
    model_config = ConfigDict(arbitrary_types_allowed=True)
    start: torch.Tensor
    end: torch.Tensor
    tokens: torch.Tensor


class WhisperGeneration(BaseModel):
    model_config = ConfigDict(arbitrary_types_allowed=True)
    sequences: torch.Tensor
    segments: list[list[WhisperSegment]]


class DownloadProgress(tqdm):
    def display(self, msg: str | None = None, pos: int | None = None) -> None:
        if self.total and self.unit == "B":
            if active_model_id is None:
                raise RuntimeError("Speech-to-text model is unavailable")
            send_progress(f"Downloading · {round(self.n * 100 / self.total)}%", active_model_id, "loading")


def send_worker_event(event: WorkerEvent) -> None:
    if response_connection is None:
        raise RuntimeError("Speech-to-text worker connection is unavailable")
    response_connection.send_bytes(encode_event(event))


def send_progress(message: str, model: ModelId, state: WorkerState) -> None:
    send_worker_event(ProgressEvent(message=message, model=model, state=state))


def audio_samples(payload: bytes) -> np.ndarray:
    samples = np.frombuffer(payload, dtype="<f4")
    if not np.isfinite(samples).all():
        raise ValueError("Audio contains a non-finite sample")
    return samples


def _finalize_segments(segments: list[Segment], fallback_text: str, total_frames: int) -> list[Segment]:
    if not segments and (stripped := fallback_text.strip()):
        segments.append(Segment(start_frame=0, end_frame=total_frames, text=stripped))
    if segments:
        segments[0].start_frame = 0
        segments[-1].end_frame = total_frames
    return segments


def transcribe_parakeet(processor: ParakeetProcessor, model: ParakeetForTDT, payload: bytes) -> Transcription:
    samples = audio_samples(payload)
    inputs = processor(samples, sampling_rate=SAMPLE_RATE)
    enc_frames = model.encoder._get_subsampling_output_length(torch.tensor([inputs["input_features"].shape[1]], device=model.device)).item()
    inputs.to(model.device, dtype=model.dtype)
    with torch.inference_mode():
        output = model.generate(**inputs, max_new_tokens=model.max_symbols_per_step * enc_frames, return_dict_in_generate=True)
    decoded, timestamps = processor.decode(output.sequences, durations=output.durations, skip_special_tokens=True)
    text = decoded[0] if isinstance(decoded, list) else decoded
    tokens = [Timestamp.model_validate(t) for t in timestamps[0]] if timestamps else []
    segments: list[Segment] = []
    seg_text, seg_start, seg_end = "", 0, 0

    def flush() -> None:
        nonlocal seg_text
        start = min(max(seg_start, 0), samples.size)
        end = min(max(seg_end, start), samples.size)
        if (stripped := seg_text.strip()) and end > start:
            segments.append(Segment(start_frame=start, end_frame=end, text=stripped))
        seg_text = ""

    for ts in tokens:
        if not ts.token:
            continue
        if not seg_text:
            seg_start = round(ts.start * SAMPLE_RATE)
        seg_text += ts.token
        seg_end = round(ts.end * SAMPLE_RATE)
        if any(sep in ts.token for sep in ".?!"):
            flush()
    flush()
    return Transcription(segments=_finalize_segments(segments, text, samples.size))


def transcribe_whisper(processor: WhisperProcessor, model: WhisperForConditionalGeneration, payload: bytes) -> Transcription:
    samples = audio_samples(payload)
    inputs = processor(samples, sampling_rate=SAMPLE_RATE, return_tensors="pt", truncation=False, padding="max_length", return_attention_mask=True)
    inputs.to(model.device, dtype=model.dtype)
    with torch.inference_mode():
        generated = WhisperGeneration.model_validate(model.generate(**inputs, return_timestamps=True, return_segments=True))
    segments = [
        Segment(start_frame=round(float(s.start) * SAMPLE_RATE), end_frame=round(float(s.end) * SAMPLE_RATE), text=t)
        for s in generated.segments[0]
        if (t := processor.decode(s.tokens, skip_special_tokens=True).strip())
    ]
    fallback = processor.batch_decode(generated.sequences, skip_special_tokens=True)[0] if not segments else ""
    return Transcription(segments=_finalize_segments(segments, fallback, samples.size))


def transcribe_qwen(
    processor: Qwen3ASRProcessor, model: Qwen3ASRForConditionalGeneration,
    aligner_processor: Qwen3ASRProcessor, aligner: Qwen3ASRForTokenClassification, payload: bytes,
) -> Transcription:
    samples = audio_samples(payload)
    if samples.size > QWEN_MAX_ALIGNMENT_SAMPLES:
        raise ValueError("Qwen transcription chunks must be at most five minutes")
    inputs = processor.apply_transcription_request(samples)
    inputs.to(model.device, dtype=model.dtype)
    with torch.inference_mode():
        output_ids = gpu.generate_token_ids(model, **inputs, max_new_tokens=1024)
    decoded_out = processor.decode(output_ids[:, inputs["input_ids"].shape[1] :], return_format="parsed")
    if not isinstance(decoded_out, list) or not decoded_out:
        raise TypeError("Qwen returned an invalid transcription")
    decoded = QwenTranscription.model_validate(decoded_out[0])
    if not (text := decoded.transcription.strip()):
        return Transcription(segments=[])
    if decoded.language not in QWEN_ALIGNMENT_LANGUAGES:
        logger.warning("No bundled alignment tokenizer for detected language=%s", decoded.language)
        return Transcription(segments=[Segment(start_frame=0, end_frame=samples.size, text=text)])
    send_progress("Aligning words...", QWEN_MODEL_ID, "transcribing")
    a_in, word_lists = aligner_processor.prepare_forced_aligner_inputs(samples, text, language=decoded.language)
    a_in.to(aligner.device, dtype=aligner.dtype)
    with torch.inference_mode():
        alignment = aligner(**a_in)
    batches = aligner_processor.decode_forced_alignment(
        logits=alignment.logits, input_ids=a_in["input_ids"], word_lists=word_lists,
        timestamp_token_id=aligner.config.timestamp_token_id,
    )
    words = [AlignedWord.model_validate(w) for w in batches[0]]
    if not words:
        return Transcription(segments=[Segment(start_frame=0, end_frame=samples.size, text=text)])
    sep = "" if decoded.language in ("Chinese", "Cantonese") else " "
    segments: list[Segment] = []
    seg_words: list[str] = []
    seg_start = seg_end = words[0].start_time
    for w in words:
        if seg_words and w.end_time - seg_start > 5:
            segments.append(Segment(start_frame=round(seg_start * SAMPLE_RATE), end_frame=round(seg_end * SAMPLE_RATE), text=sep.join(seg_words)))
            seg_words, seg_start = [], w.start_time
        seg_words.append(w.text)
        seg_end = w.end_time
    segments.append(Segment(start_frame=round(seg_start * SAMPLE_RATE), end_frame=round(seg_end * SAMPLE_RATE), text=sep.join(seg_words)))
    return Transcription(segments=_finalize_segments(segments, text, samples.size))


def _download(repo_id: str) -> str:
    logger.info("Resolving model files for %s", repo_id)
    return snapshot_download(
        repo_id, allow_patterns=MODEL_FILE_PATTERNS, ignore_patterns=["*.fp32.safetensors"],
        max_workers=1, tqdm_class=DownloadProgress,
    )


def _to_eval(model: torch.nn.Module, device: torch.device) -> None:
    type(model).to(model, device)
    model.eval()


def load_transcriber(model_id: ModelId, device: torch.device) -> Transcriber:
    dtype = gpu.inference_dtype(device)
    send_progress("Checking model...", model_id, "loading")
    path = _download(model_id)
    send_progress("Loading processor...", model_id, "loading")
    logger.info("Loading processor from %s", path)
    if model_id == PARAKEET_MODEL_ID:
        proc = ParakeetProcessor.from_pretrained(path)
        send_progress("Loading weights...", model_id, "loading")
        model = ParakeetForTDT.from_pretrained(path, dtype=dtype)
        send_progress("Moving to device...", model_id, "loading")
        _to_eval(model, device)
        return lambda payload: transcribe_parakeet(proc, model, payload)
    if model_id in WHISPER_MODEL_IDS:
        w_proc = WhisperProcessor.from_pretrained(path)
        send_progress("Loading weights...", model_id, "loading")
        w_model = WhisperForConditionalGeneration.from_pretrained(path, dtype=dtype)
        send_progress("Moving to device...", model_id, "loading")
        _to_eval(w_model, device)
        return lambda payload: transcribe_whisper(w_proc, w_model, payload)
    if model_id == QWEN_MODEL_ID:
        q_proc = Qwen3ASRProcessor.from_pretrained(path)
        send_progress("Loading weights...", model_id, "loading")
        q_model = Qwen3ASRForConditionalGeneration.from_pretrained(path, dtype=dtype)
        send_progress("Checking aligner...", model_id, "loading")
        a_path = _download(QWEN_ALIGNER_ID)
        send_progress("Loading aligner...", model_id, "loading")
        a_proc = Qwen3ASRProcessor.from_pretrained(a_path)
        aligner = Qwen3ASRForTokenClassification.from_pretrained(a_path, dtype=dtype)
        send_progress("Moving to device...", model_id, "loading")
        _to_eval(q_model, device)
        _to_eval(aligner, device)
        return lambda payload: transcribe_qwen(q_proc, q_model, a_proc, aligner, payload)
    raise ValueError(f"Unsupported speech-to-text model: {model_id}")


def run(connection: Connection, model_id: ModelId, device_name: str) -> None:
    global active_model_id, response_connection
    response_connection, active_model_id = connection, model_id
    device = torch.device(device_name)
    logger.info("Worker pid=%d initializing model=%s device=%s", os.getpid(), model_id, device)
    try:
        send_progress("Runtime ready", model_id, "loading")
        transcribe = load_transcriber(model_id, device)
        send_progress("Model ready", model_id, "ready")
        logger.info("Model is ready model=%s", model_id)
    except Exception as exc:
        logger.exception("Speech-to-text worker initialization failed")
        send_worker_event(ErrorEvent(code="worker_initialization_failed", message=str(exc)))
        connection.close()
        return
    while True:
        try:
            payload = connection.recv_bytes()
        except EOFError:
            break
        try:
            send_progress("Preparing audio...", model_id, "transcribing")
            logger.info("Transcribing %d audio bytes", len(payload))
            send_progress("Transcribing...", model_id, "transcribing")
            result = transcribe(payload)
            if device.type == "cuda":
                with torch.cuda.device(device):
                    torch.cuda.empty_cache()
            send_worker_event(ResultEvent(result=result))
            del payload, result
            logger.info("Transcription completed model=%s", model_id)
        except Exception as exc:
            logger.exception("Transcription failed")
            send_worker_event(ErrorEvent(code="transcription_failed", message=str(exc)))
            connection.close()
            return
    logger.info("Worker input closed; shutting down")
    connection.close()
