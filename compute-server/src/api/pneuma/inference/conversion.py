import logging
import traceback
from collections.abc import Generator
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path
from typing import Literal

import librosa
import numpy as np
import torch
import torch.nn.functional as F

from api.pneuma.inference.f0 import extract_f0
from api.pneuma.inference.hubert import HubertModelWrapper, content_model_for_version
from api.pneuma.inference.models_v2 import SpeakerConditionedSynthesizer
from api.pneuma.inference.models_v3 import PneumaModel, build_synthesizer
from api.pneuma.inference.runtime import (
    ModelVersion,
    PitchMethod,
    chunk_config,
    convert_legacy_inference_checkpoint,
    empty_cache,
    get_device,
    hubert_output_layer,
    is_cuda_oom,
    load_inference_checkpoint,
    to_half_or_float,
    use_half_precision,
)

logger = logging.getLogger("shrimply.pneuma")
SAMPLE_RATE = 16_000
WINDOW = 160

type ConversionStatus = Literal["running", "success", "error"]
type ConversionEvent = tuple[ConversionStatus, str, tuple[int, np.ndarray] | None]


@dataclass(frozen=True, slots=True)
class LoadedVoiceModel:
    net_g: PneumaModel
    target_sr: int
    version: ModelVersion


def _coerce_mono_f32(raw_audio: np.ndarray) -> np.ndarray:
    arr = np.asarray(raw_audio)
    if np.issubdtype(arr.dtype, np.integer):
        info = np.iinfo(arr.dtype)
        scale = float(info.max + 1 if np.issubdtype(arr.dtype, np.signedinteger) else info.max)
        arr = arr.astype(np.float32) / scale
    elif np.issubdtype(arr.dtype, np.floating):
        arr = arr.astype(np.float32, copy=False)
    else:
        raise TypeError(f"Unsupported audio dtype: {arr.dtype}")
    if arr.ndim == 1:
        return arr
    if arr.ndim == 2:
        return arr[:, 0] if arr.shape[1] == 1 else arr.mean(axis=1, dtype=np.float32)
    raise TypeError(f"Expected 1D or 2D audio, got shape {arr.shape}")


def _adjust_speed(audio: np.ndarray, sr: int, speed: float, *, maintain_pitch: bool) -> np.ndarray:
    if not np.isfinite(speed) or not 0.5 <= speed <= 2.0:
        raise ValueError(f"Audio speed must be between 0.5x and 2.0x, got {speed!r}.")
    if np.isclose(speed, 1.0):
        return audio
    if maintain_pitch:
        return np.asarray(librosa.effects.time_stretch(audio, rate=speed), dtype=np.float32).reshape(-1)
    return np.asarray(librosa.resample(audio, orig_sr=sr, target_sr=max(1, round(sr / speed))), dtype=np.float32).reshape(-1)


def _normalize_input(audio: np.ndarray, max_volume: float = 0.9, blend: float = 0.75) -> np.ndarray:
    peak = float(np.abs(audio).max()) if audio.size else 0.0
    if peak <= 0.0:
        return audio
    return np.asarray((audio / peak * (max_volume * blend)) + (1.0 - blend) * audio, dtype=np.float32)


def _resolve_model_path(model_name: str, weight_root: Path) -> Path:
    root = weight_root.resolve()
    path = (root / model_name).resolve()
    if not path.is_relative_to(root):
        raise ValueError("Voice model must be inside the configured model directory")
    st = path.with_suffix(".safetensors")
    if path.suffix:
        return path if path == st else convert_legacy_inference_checkpoint(path)
    if st.exists():
        return st
    if (pth := path.with_suffix(".pth")).exists():
        return convert_legacy_inference_checkpoint(pth)
    return path


@lru_cache(maxsize=1)
def _load_voice_model(model_path: Path, mtime_ns: int, size: int, is_half: bool) -> LoadedVoiceModel:
    logger.info("Loading voice model from %s (mtime_ns=%d, size=%d)", model_path, mtime_ns, size)
    weights, target_sr, version = load_inference_checkpoint(model_path)
    net_g = build_synthesizer(version)
    net_g.load_state_dict(weights, strict=True)
    net_g = to_half_or_float(net_g, is_half, "model")
    net_g.dec.remove_weight_norm()
    return LoadedVoiceModel(net_g.to(get_device()).eval(), target_sr, version)


def _synthesize_segment(
    content_model: HubertModelWrapper,
    net_g: PneumaModel,
    audio: np.ndarray,
    coarse_pitch: torch.Tensor,
    continuous_f0: torch.Tensor,
    *,
    is_half: bool,
    output_layer: int,
) -> np.ndarray:
    device = get_device()
    feats = to_half_or_float(torch.from_numpy(audio), is_half, "audio features").view(1, -1).to(device)
    padding_mask = torch.zeros(feats.shape, dtype=torch.bool, device=device)
    with torch.no_grad():
        feats = content_model.extract_features(feats, padding_mask, output_layer=output_layer)[0]
        feats = F.interpolate(feats.permute(0, 2, 1), scale_factor=2).permute(0, 2, 1)
        p_len = min(audio.shape[0] // WINDOW, feats.shape[1])
        p_len_t = torch.tensor([p_len], device=device, dtype=torch.int32)
        if isinstance(net_g, SpeakerConditionedSynthesizer):
            out = net_g.infer(feats, p_len_t, coarse_pitch[:, :p_len], continuous_f0[:, :p_len])
        else:
            out = net_g.infer(feats, p_len_t, continuous_f0[:, :p_len])
        segment = np.asarray(out[0, 0].cpu().float().numpy(), dtype=np.float32)
    del feats, p_len_t, padding_mask
    empty_cache()
    return segment


def _oom_message(stage: str, error: BaseException) -> str:
    detail = str(error).splitlines()[0].strip()
    return f"CUDA out of memory while {stage}." + (f" {detail}" if detail else "")


def convert_voice_iter(
    model_name: str,
    input_audio: tuple[int, np.ndarray],
    pitch_offset: int,
    f0_method: PitchMethod,
    *,
    weight_root: Path,
    speed: float = 1.0,
    maintain_pitch: bool = True,
) -> Generator[ConversionEvent, None, None]:
    model_name = model_name.strip()
    if not model_name:
        yield "error", "Model is required.", None
        return
    sr, raw_audio = input_audio
    if model_name.lower() == "none":
        try:
            if sr <= 0:
                raise ValueError(f"Expected a positive sample rate, got {sr}.")
            audio = _coerce_mono_f32(raw_audio)
            if audio.size == 0:
                raise ValueError("Audio is required.")
            audio = _adjust_speed(audio, sr, speed, maintain_pitch=maintain_pitch)
            yield "running", "Input audio prepared.", None
            yield "success", "No model selected; returned prepared input audio.", (sr, audio)
        except Exception as err:
            msg = _oom_message("preparing input audio", err) if is_cuda_oom(err) else f"Failed with error:\n{traceback.format_exc()}"
            logger.warning(msg)
            yield "error", msg, None
        return

    yield "running", "Loading voice model.", None
    is_half = use_half_precision()
    try:
        model_path = _resolve_model_path(model_name, weight_root)
        st = model_path.stat()
        model = _load_voice_model(model_path, st.st_mtime_ns, st.st_size, is_half)
    except Exception as err:
        msg = _oom_message("loading voice model", err) if is_cuda_oom(err) else f"Failed with error:\n{traceback.format_exc()}"
        logger.warning(msg)
        yield "error", msg, None
        return
    yield "running", "Voice model ready.", None

    try:
        audio = _adjust_speed(_coerce_mono_f32(raw_audio), sr, speed, maintain_pitch=maintain_pitch)
        if sr != SAMPLE_RATE:
            if audio.size < 10:
                raise ValueError(f"Mono audio signal length ({audio.size}) is too small to resample.")
            audio = np.asarray(librosa.resample(audio, orig_sr=sr, target_sr=SAMPLE_RATE), dtype=np.float32).reshape(-1)
        audio = _normalize_input(audio)
        yield "running", "Input audio prepared.", None
        yield "running", "Loading content model.", None
        content_model = content_model_for_version(model.version)
        yield "running", "Content model ready.", None

        x_pad, x_query, x_center, x_max = chunk_config()
        t_pad, t_pad_tgt = SAMPLE_RATE * x_pad, model.target_sr * x_pad
        t_pad2, t_query, t_center, t_max = t_pad * 2, SAMPLE_RATE * x_query, SAMPLE_RATE * x_center, SAMPLE_RATE * x_max

        split_points: list[int] = []
        audio_ref = np.pad(audio, (WINDOW // 2, WINDOW // 2), mode="reflect")
        if audio_ref.shape[0] > t_max:
            audio_sum = np.zeros_like(audio)
            for i in range(WINDOW):
                audio_sum += np.abs(audio_ref[i : i - WINDOW])
            for t in range(t_center, audio.shape[0], t_center):
                win = audio_sum[t - t_query : t + t_query]
                split_points.append(t - t_query + int(np.where(win == win.min())[0][0]))

        audio_pad = np.asarray(np.pad(audio, (t_pad, t_pad), mode="reflect"), dtype=np.float32)
        p_len = audio_pad.shape[0] // WINDOW
        device = get_device()
        coarse_pitch, continuous_f0 = extract_f0(
            torch.as_tensor(audio_pad, device=device, dtype=torch.float32),
            p_len, pitch_offset, f0_method, is_half=is_half, window=WINDOW, sr=SAMPLE_RATE,
        )
        coarse_pitch = coarse_pitch[:p_len].to(device=device, dtype=torch.int32).unsqueeze(0)
        continuous_f0 = continuous_f0[:p_len].to(device=device, dtype=torch.float32).unsqueeze(0)
        yield "running", f"Extracted F0 with {f0_method}", None

        layer = hubert_output_layer(model.version)
        segments: list[np.ndarray] = []
        total_segments = len(split_points) + 1
        start = 0
        for idx, raw_sp in enumerate([*split_points, None]):
            sp = None if raw_sp is None else raw_sp // WINDOW * WINDOW
            seg_audio = audio_pad[start:] if sp is None else audio_pad[start : sp + t_pad2 + WINDOW]
            p_end = None if sp is None else (sp + t_pad2) // WINDOW
            seg = _synthesize_segment(
                content_model, model.net_g, seg_audio,
                coarse_pitch[:, start // WINDOW : p_end],
                continuous_f0[:, start // WINDOW : p_end],
                is_half=is_half, output_layer=layer,
            )
            segments.append(seg[t_pad_tgt:-t_pad_tgt])
            yield "running", f"Segment {idx + 1}/{total_segments} converted", None
            if sp is not None:
                start = sp

        audio_opt = np.asarray(np.concatenate(segments), dtype=np.float32)
        peak = float(np.abs(audio_opt).max()) if audio_opt.size else 0.0
        if peak > 0.99:
            audio_opt = np.asarray(audio_opt / peak * 0.99, dtype=np.float32)
        del coarse_pitch, continuous_f0
        empty_cache()
        yield "success", "Conversion completed.", (model.target_sr, audio_opt)
    except Exception as err:
        msg = _oom_message("converting audio", err) if is_cuda_oom(err) else f"Failed with error:\n{traceback.format_exc()}"
        logger.warning(msg)
        yield "error", msg, None
