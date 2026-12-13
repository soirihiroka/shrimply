from collections import OrderedDict
from hashlib import sha256
import logging
from multiprocessing.connection import Connection
import os
from pathlib import Path
import warnings

from huggingface_hub import snapshot_download
from huggingface_hub.constants import HF_HUB_CACHE
import msgspec
import numpy as np
from numpy.typing import NDArray
import torch

from api import gpu, log_failure, public_error_message
from api.media import PcmAudio, encode_wav
from api.model_progress import StreamedModelProgress, stream_model_progress
from api.resource import send_worker_event as _send
from api.tts.index_tts_2_0.audio_features import decode_audio
from api.tts.index_tts_2_0.inference import synthesize as synthesize_index
from api.tts.index_tts_2_0.model_loader import IndexModels, download_model_paths, load_models
from api.tts.protocol import (
    ErrorEvent, ModelId, Precision, ProgressEvent, Rational, ResultEvent,
    SYNTHESIS_REQUEST_VALIDATOR, Speech, WorkerEvent,
)
from api.tts.qwen import Qwen3TTSModel, VoiceClonePromptItem, prepare_qwen_model
from api.tts.requests import (
    IndexTts2Request, QwenCustomVoiceRequest, QwenVoiceCloneRequest, QwenVoiceDesignRequest,
    parse_request, request_precision,
)

logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(name)s: %(message)s")
logger = logging.getLogger("shrimply.tts_worker")
VOICE_CLONE_PROMPT_CACHE_ENTRIES = 8
type VoiceClonePromptCacheKey = tuple[bytes, int | None, int | None, str | None, bool]
type VoiceClonePromptCache = OrderedDict[VoiceClonePromptCacheKey, list[VoiceClonePromptItem]]


def speech_from_samples(samples: NDArray[np.float32], sample_rate: int, speed_factor: Rational | None = None) -> Speech:
    if samples.ndim != 1 or samples.size == 0:
        raise ValueError("The TTS model returned invalid mono audio")
    if not np.isfinite(samples).all():
        raise ValueError("The TTS model returned non-finite audio")
    return Speech(wav=encode_wav(samples, sample_rate), speed_factor=speed_factor or Rational(numerator=1, denominator=1))


def synthesize_qwen(
    model: Qwen3TTSModel,
    request: QwenCustomVoiceRequest | QwenVoiceCloneRequest | QwenVoiceDesignRequest,
    voice_clone_prompts: VoiceClonePromptCache,
) -> Speech:
    with warnings.catch_warnings():
        warnings.filterwarnings("ignore", message=r"Passing `repetition_penalty` with `inputs_embeds`.*", category=UserWarning, module="transformers.generation.utils")
        match request:
            case QwenCustomVoiceRequest():
                wavs, rate = model.generate_custom_voice(text=request.text, language=request.language, speaker=request.speaker, instruct=request.instruction)
            case QwenVoiceCloneRequest():
                pcm = request.reference_audio if isinstance(request.reference_audio, PcmAudio) else None
                key = (sha256(request.reference_audio.data).digest(), pcm.sample_rate if pcm else None, pcm.channels if pcm else None, request.reference_text, request.audio_only)
                prompt = voice_clone_prompts.pop(key, None)
                if prompt is None:
                    ref = decode_audio(request.reference_audio)
                    prompt = model.create_voice_clone_prompt(
                        ref_audio=(ref.samples.squeeze(0).numpy(), ref.sample_rate),
                        ref_text=request.reference_text, x_vector_only_mode=request.audio_only,
                    )
                    if len(voice_clone_prompts) == VOICE_CLONE_PROMPT_CACHE_ENTRIES:
                        voice_clone_prompts.popitem(last=False)
                else:
                    logger.info("Reusing cached Qwen voice clone prompt")
                voice_clone_prompts[key] = prompt
                wavs, rate = model.generate_voice_clone(text=request.text, language=request.language, voice_clone_prompt=prompt)
            case QwenVoiceDesignRequest():
                wavs, rate = model.generate_voice_design(text=request.text, language=request.language, instruct=request.instruction)
    if len(wavs) != 1:
        raise ValueError(f"Qwen returned {len(wavs)} audio results instead of one")
    return speech_from_samples(np.asarray(wavs[0], dtype=np.float32), rate)


def run(connection: Connection, model_id: ModelId, device_name: str, precision: Precision) -> None:
    def send(event: WorkerEvent) -> None:
        _send(connection, event)

    device = torch.device(device_name)
    logger.info("Worker pid=%d initializing model=%s device=%s precision=%s", os.getpid(), model_id, device, precision)
    try:
        send(ProgressEvent(message="Checking model...", model=model_id, state="loading"))
        qwen_model: Qwen3TTSModel | None = None
        voice_clone_prompts: VoiceClonePromptCache = OrderedDict()
        index_models: IndexModels | None = None
        dtype = gpu.inference_dtype(device, precision)
        model_progress = lambda msg: send(ProgressEvent(message=msg, model=model_id, state="loading"))
        with stream_model_progress(model_progress):
            if model_id in ("IndexTeam/IndexTTS-2", "IndexTeam/IndexTTS-2.5"):
                paths = download_model_paths(Path(HF_HUB_CACHE), "2.5" if model_id == "IndexTeam/IndexTTS-2.5" else "2.0")
                model_progress("Loading weights...")
                index_models = load_models(paths, device, dtype)
            else:
                path = snapshot_download(model_id, ignore_patterns=["*.fp32.safetensors"], max_workers=1, tqdm_class=StreamedModelProgress)
                model_progress("Loading weights...")
                qwen_model = Qwen3TTSModel.from_pretrained(path, device_map=device, dtype=dtype, attn_implementation="sdpa")
                model_progress("Preparing model runtime...")
                prepare_qwen_model(qwen_model)
        send(ProgressEvent(message="Model ready", model=model_id, state="ready"))
        logger.info("Model is ready model=%s dtype=%s", model_id, dtype)
    except Exception as exc:
        log_failure(logger, "Text-to-speech worker initialization failed", exc)
        msg = "Not enough GPU memory to load the text-to-speech model. Try a lower precision." if isinstance(exc, torch.OutOfMemoryError) else public_error_message(exc)
        send(ErrorEvent(code="worker_initialization_failed", message=msg))
        connection.close()
        return
    while True:
        try:
            payload = connection.recv_bytes()
        except EOFError:
            break
        try:
            wire = SYNTHESIS_REQUEST_VALIDATOR.validate_python(msgspec.msgpack.decode(payload))
            req = parse_request(wire)
            if req.model != model_id:
                raise ValueError(f"Worker loaded {model_id}, but received request for {req.model}")
            if request_precision(wire) != precision:
                raise ValueError(f"Worker loaded {precision}, but received a different precision")
            send(ProgressEvent(message="Generating...", model=model_id, state="generating"))
            logger.info("Generating speech model=%s text_length=%d", model_id, len(req.text))
            if isinstance(req, IndexTts2Request):
                if index_models is None:
                    raise RuntimeError(f"{req.model} worker did not load its model")
                out = synthesize_index(index_models, req, lambda _v, msg: send(ProgressEvent(message=msg, model=req.model, state="generating")))
                speech = speech_from_samples(
                    out.waveform.squeeze(0).contiguous().float().numpy(), out.sample_rate,
                    speed_factor=Rational(numerator=out.speed_factor.numerator, denominator=out.speed_factor.denominator),
                )
            else:
                if qwen_model is None:
                    raise RuntimeError("Qwen worker did not load its model")
                speech = synthesize_qwen(qwen_model, req, voice_clone_prompts)
            if device.type == "cuda":
                with torch.cuda.device(device):
                    torch.cuda.empty_cache()
            send(ResultEvent(result=speech))
            del payload, wire, req, speech
            logger.info("Speech generation completed model=%s", model_id)
        except Exception as exc:
            log_failure(logger, "Speech generation failed", exc)
            send(ErrorEvent(code="generation_failed", message=public_error_message(exc)))
            connection.close()
            return
    logger.info("Worker input closed; shutting down")
    connection.close()
