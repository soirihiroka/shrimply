from collections import OrderedDict
from fractions import Fraction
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

from api import gpu
from api.media import PcmAudio, encode_wav
from api.model_progress import StreamedModelProgress, stream_model_progress
from api.resource import run_worker_loop
from api.tts.index_tts_2_0.audio_features import decode_audio
from api.tts.index_tts_2_0.inference import synthesize as synthesize_index
from api.tts.index_tts_2_0.model_loader import IndexModels, download_model_paths, load_models
from api.tts.protocol import (
    ModelId, Precision, ProgressEvent, Rational, ResultEvent, SYNTHESIS_REQUEST_VALIDATOR, Speech,
)
from api.tts.qwen import Qwen3TTSModel, VoiceClonePromptItem, prepare_qwen_model
from api.tts.requests import (
    DurationTiming, IndexTts2Request, OpenYukkuriRequest, QwenCustomVoiceRequest, QwenVoiceCloneRequest,
    QwenVoiceDesignRequest, parse_request, request_precision,
)
from api.tts.yukkuri import OpenYukkuriSynthesizer, SynthesisParams

logger = logging.getLogger("shrimply.tts_worker")
VOICE_CLONE_PROMPT_CACHE_ENTRIES = 8
type VoiceClonePromptCacheKey = tuple[bytes, int | None, int | None, str | None, bool]
type VoiceClonePromptCache = OrderedDict[VoiceClonePromptCacheKey, list[VoiceClonePromptItem]]


def speech_from_samples(samples: NDArray[np.float32], sample_rate: int, speed_factor: Fraction | None = None) -> Speech:
    if samples.ndim != 1 or samples.size == 0:
        raise ValueError("The TTS model returned invalid mono audio")
    if not np.isfinite(samples).all():
        raise ValueError("The TTS model returned non-finite audio")
    sf = Rational(numerator=speed_factor.numerator, denominator=speed_factor.denominator) if speed_factor is not None else Rational(numerator=1, denominator=1)
    return Speech(wav=encode_wav(samples, sample_rate), speed_factor=sf)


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
                if (prompt := voice_clone_prompts.pop(key, None)) is None:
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
    device = torch.device(device_name)

    def init(send):
        logger.info("Worker pid=%d initializing model=%s device=%s precision=%s", os.getpid(), model_id, device, precision)
        send(ProgressEvent(message="Checking model...", model=model_id, state="loading"))
        qwen_model: Qwen3TTSModel | None = None
        index_models: IndexModels | None = None
        yukkuri_synth: OpenYukkuriSynthesizer | None = None
        dtype = torch.float32 if model_id == "shrimply/open-yukkuri" else gpu.inference_dtype(device, precision)
        def model_progress(msg: str) -> None: send(ProgressEvent(message=msg, model=model_id, state="loading"))
        with stream_model_progress(model_progress):
            if model_id == "shrimply/open-yukkuri":
                model_progress("Initializing Open Yukkuri...")
                yukkuri_synth = OpenYukkuriSynthesizer()
            elif model_id in ("IndexTeam/IndexTTS-2", "IndexTeam/IndexTTS-2.5"):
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
        return qwen_model, index_models, yukkuri_synth, OrderedDict()

    def handle(payload: bytes, state, send) -> None:
        qwen_model, index_models, yukkuri_synth, voice_clone_prompts = state
        wire = SYNTHESIS_REQUEST_VALIDATOR.validate_python(msgspec.msgpack.decode(payload))
        req = parse_request(wire)
        if req.model != model_id:
            raise ValueError(f"Worker loaded {model_id}, but received request for {req.model}")
        if request_precision(wire) != precision:
            raise ValueError(f"Worker loaded {precision}, but received a different precision")
        send(ProgressEvent(message="Generating...", model=model_id, state="generating"))
        logger.info("Generating speech model=%s text_length=%d", model_id, len(req.text))
        if isinstance(req, OpenYukkuriRequest):
            if yukkuri_synth is None:
                raise RuntimeError("Open Yukkuri worker did not initialize its synthesizer")
            params = SynthesisParams(
                voice=req.voice, character=req.character,
                speed_factor=Fraction(1) if isinstance(req.timing, DurationTiming) else req.timing.factor,
                duration=req.timing.seconds if isinstance(req.timing, DurationTiming) else None,
                pitch=req.pitch, accent=req.accent, timbre=req.timbre, breathiness=req.breathiness,
            )
            wav, rate, used_speed = yukkuri_synth.synthesize(req.text, req.language, params)
            speech = speech_from_samples(wav, rate, speed_factor=used_speed)
        elif isinstance(req, IndexTts2Request):
            if index_models is None:
                raise RuntimeError(f"{req.model} worker did not load its model")
            out = synthesize_index(index_models, req, lambda _v, msg: send(ProgressEvent(message=msg, model=req.model, state="generating")))
            speech = speech_from_samples(out.waveform.squeeze(0).contiguous().float().numpy(), out.sample_rate, speed_factor=out.speed_factor)
        else:
            if qwen_model is None:
                raise RuntimeError("Qwen worker did not load its model")
            speech = synthesize_qwen(qwen_model, req, voice_clone_prompts)
        send(ResultEvent(result=speech))
        logger.info("Speech generation completed model=%s", model_id)

    run_worker_loop(
        connection, device_name, worker_logger=logger, label="Text-to-speech",
        init=init, handle=handle, error_code="generation_failed", exit_on_error=True, sanitize_errors=True,
        init_oom_message="Not enough GPU memory to load the text-to-speech model. Try a lower precision.",
    )
