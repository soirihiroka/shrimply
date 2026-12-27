"""Admission budgets for speech models, in bytes."""

from dataclasses import replace
from fractions import Fraction
from importlib import import_module
from io import BytesIO
from math import ceil

import soundfile
import torch

from api import gpu, resource
from api.media import AudioUpload, FLOAT_BYTES, PcmAudio
from api.tts.catalog import (
    INDEX_GPT_LAYERS, INDEX_GPT_WIDTH, INDEX_HOP_LENGTH, INDEX_MAX_ACOUSTIC_SEQUENCE,
    INDEX_REFERENCE_SECONDS, INDEX_SAMPLE_RATE,
)
from api.tts.requests import AudioEmotion, DurationTiming, IndexTts2Request, TextEmotion

MIB = 1024**2
GIB = 1024 * MIB
_QWEN_TOKENIZER = 170_557_441
_QWEN_PARAMETERS = {
    "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice": 905_788_672,
    "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice": 1_916_676_352,
    "Qwen/Qwen3-TTS-12Hz-0.6B-Base": 914_643_008,
    "Qwen/Qwen3-TTS-12Hz-1.7B-Base": 1_928_677_440,
    "Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign": 1_916_676_352,
}


def qwen_profile(model: str, dtype: torch.dtype, native: bool) -> resource.ResourceProfile:
    parameters = _QWEN_PARAMETERS[model]
    # The native codec and speaker encoders remain FP32.
    return resource.ResourceProfile(
        resident_ram=GIB if native else 0, active_ram=2 * GIB,
        resident_vram=parameters * dtype.itemsize + (GIB if native else _QWEN_TOKENIZER * dtype.itemsize),
        active_vram=3 * GIB if native else (2 if "1.7B" in model else 1) * GIB,
    )


def _reference_seconds(audio: AudioUpload) -> Fraction:
    limit = Fraction(INDEX_REFERENCE_SECONDS)
    if isinstance(audio, PcmAudio):
        return min(limit, Fraction(len(audio.data), FLOAT_BYTES * audio.channels * audio.sample_rate))
    try:
        info = soundfile.info(BytesIO(audio.data))
    except soundfile.SoundFileError:
        # PyAV also accepts containers without a duration libsndfile can read.
        return limit
    if info.frames <= 0 or info.samplerate <= 0:
        return limit
    return min(limit, Fraction(info.frames, info.samplerate))


# Measured on Maxwell and Turing. Rendering grew by 933 MiB from 10 to
# 20 seconds. Encoding a new 15-second reference took up to 1898 MiB.
_RENDER_BYTES_PER_SECOND = 96 * MIB
_REFERENCE_BYTES_PER_SECOND = 144 * MIB
_DECODER_SCRATCH = 128 * MIB


def _render_seconds(request: IndexTts2Request) -> Fraction:
    # Segments are rendered separately. Estimate 80 ms per UTF-8 byte,
    # capped by four bytes per text token and the mel limit.
    text_bytes = min(len(request.text.encode()), 4 * request.max_text_tokens_per_segment)
    mel_rate = 25 if request.language is not None else 50
    natural = min(Fraction(80 * text_bytes, 1000), Fraction(request.sampling.max_mel_tokens, mel_rate))
    if isinstance(request.timing, DurationTiming):
        # Duration warping renders the unmodified speech first.
        seconds = max(natural, request.timing.seconds)
    else:
        seconds = natural / request.timing.factor
    return min(seconds, Fraction(INDEX_MAX_ACOUSTIC_SEQUENCE * INDEX_HOP_LENGTH, INDEX_SAMPLE_RATE))


def _native_index(request: IndexTts2Request, dtype: torch.dtype) -> resource.ResourceProfile:
    from api.tts.index_tts import MODEL_VERSIONS, native

    ext = import_module("_shrimply_inference")
    multilingual = request.language is not None
    fp32 = dtype == torch.float32
    # RTX 2060 retained 3214/2344 MiB with the speaker and scratch cached.
    resident = (3328 if fp32 else 2560) * MIB
    if not multilingual:
        resident += 512 * MIB
    # Prompt rows include conditioning, speed, text boundaries and BOS.
    generated = request.sampling.num_beams * request.sampling.max_mel_tokens
    rows = request.max_text_tokens_per_segment + (6 if multilingual else 37) + generated
    decoder = min(ext.MAX_KV_BYTES, rows * ext.INDEX_KV_ROW_BYTES)
    if not multilingual:
        decoder += generated * INDEX_GPT_WIDTH * FLOAT_BYTES  # Index 2 also retains GPT history.
    # Speaker and emotion references are encoded one at a time.
    reference = _reference_seconds(request.voice)
    if isinstance(request.emotion, AudioEmotion) and request.emotion.strength > 0:
        reference = max(reference, _reference_seconds(request.emotion.audio))
    # Exporting missing assets needs CPU weights and conversion buffers.
    ready = native.assets_ready(native.asset_path(MODEL_VERSIONS[request.model]))
    return resource.ResourceProfile(
        resident_ram=GIB, active_ram=GIB if ready else 12 * GIB,
        resident_vram=resident, lazy_vram=(2304 if fp32 else 1536) * MIB,
        active_vram=max(ceil(reference * _REFERENCE_BYTES_PER_SECOND), decoder + _DECODER_SCRATCH),
    )


def _torch_index(request: IndexTts2Request, dtype: torch.dtype) -> resource.ResourceProfile:
    # Parameter counts from the checkpoints. Only the GPT and classifier
    # use reduced precision on Index 2.5. Include allocator and cache slack.
    multilingual = request.language is not None
    gpt = 812_289_460 if multilingual else 865_980_639
    encoder = 580_493_120
    codec = 50_583_312 if multilingual else 44_289_808
    acoustic = 103_668_688 + 6_848_544 + 112_231_249  # acoustic, speaker, vocoder
    runtime_bytes = FLOAT_BYTES if multilingual else dtype.itemsize
    # PyTorch duplicates prompt keys and values across beams.
    rows = (request.max_text_tokens_per_segment + request.sampling.max_mel_tokens) * request.sampling.num_beams
    decoder = rows * INDEX_GPT_LAYERS * 2 * INDEX_GPT_WIDTH * dtype.itemsize
    return resource.ResourceProfile(
        resident_ram=encoder * runtime_bytes if gpu.device.startswith("cuda:") else 0,
        active_ram=3 * GIB,
        resident_vram=gpt * dtype.itemsize + (encoder + codec + acoustic) * runtime_bytes + 256 * MIB,
        lazy_vram=596_049_920 * dtype.itemsize + 64 * MIB,
        active_vram=decoder + _DECODER_SCRATCH,
    )


def index_profile(request: IndexTts2Request, dtype: torch.dtype, native: bool) -> resource.ResourceProfile:
    profile = _native_index(request, dtype) if native else _torch_index(request, dtype)
    # Reference encoding, decoding, rendering and classification run sequentially.
    workspace = max(GIB, profile.active_vram, ceil(_render_seconds(request) * _RENDER_BYTES_PER_SECOND))
    uploads = len(request.voice.data)
    classifier = 0
    emotion = request.emotion
    if isinstance(emotion, AudioEmotion):
        uploads += len(emotion.audio.data)
    elif isinstance(emotion, TextEmotion) and (not native or emotion.strength > 0):
        classifier = profile.lazy_vram
        workspace = max(workspace, len((emotion.text or request.text).encode()) * 512 * 1024)
    return replace(profile, active_ram=profile.active_ram + uploads, lazy_vram=classifier, active_vram=workspace)
