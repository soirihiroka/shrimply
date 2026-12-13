import logging
import re
import tempfile
from collections.abc import Callable
from contextlib import AbstractContextManager, nullcontext
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path
from typing import Literal, TypeVar

import torch
from pydantic import TypeAdapter
from safetensors import safe_open
from safetensors.torch import load_file, save_file
from torch import nn

import env
from api.pneuma.protocol import PitchMethod

logger = logging.getLogger("shrimply.pneuma")

type ModelVersion = Literal["v2", "v3", "v3.2", "v3.3"]
MODEL_VERSION_ADAPTER = TypeAdapter(ModelVersion)
LEGACY_RVC_REPO_ID = "lj1995/VoiceConversionWebUI"
TRAINING_SAMPLE_RATE = 48_000
FILTER_LENGTH = 2_048
MODEL_CACHE_DIR = Path.cwd() / ".cache" / "models"

_M = TypeVar("_M", bound=nn.Module)
_T = TypeVar("_T")


def model_cache_dir(name: str) -> Path:
    return MODEL_CACHE_DIR / name


def hubert_output_layer(version: ModelVersion) -> int:
    return 9 if version in {"v3.2", "v3.3"} else 12


@lru_cache(maxsize=1)
def get_device() -> torch.device:
    device = torch.device(env.pneuma_device())
    if device.type == "cuda" and not torch.cuda.is_available():
        raise RuntimeError(f"Pneuma requested unavailable device {device}")
    return device


def use_half_precision() -> bool:
    return get_device().type == "cuda"


def to_half_or_float(obj: _T, is_half: bool, label: str = "tensor") -> _T:
    if is_half:
        try:
            return getattr(obj, "half")()
        except Exception as exc:
            logger.warning("Could not convert %s to half; keeping float32. Error: %s", label, exc)
    return getattr(obj, "float")()


def prepare_model(model: _M) -> _M:
    return model.to(get_device()).eval()


def autocast() -> AbstractContextManager[torch.autocast] | AbstractContextManager[None]:
    return torch.autocast(device_type="cuda", dtype=torch.float16) if use_half_precision() else nullcontext()


def empty_cache() -> None:
    if get_device().type == "cuda":
        torch.cuda.empty_cache()


def is_cuda_oom(error: BaseException) -> bool:
    return isinstance(error, torch.OutOfMemoryError) or "CUDA out of memory" in str(error)


def resolve_safetensors_asset(
    *,
    safetensors_path: Path,
    convert_legacy: Callable[[Path, Path], Path | None],
    asset_name: str,
    download_legacy: Callable[[Path], Path],
) -> Path:
    if safetensors_path.exists():
        return safetensors_path
    with tempfile.TemporaryDirectory() as temp_dir_str:
        source_path = download_legacy(Path(temp_dir_str))
        if not source_path.exists():
            raise RuntimeError(f"Downloader for {asset_name} returned non-existent path: {source_path}")
        safetensors_path.parent.mkdir(parents=True, exist_ok=True)
        output_path = convert_legacy(source_path, safetensors_path) or safetensors_path
        if not output_path.exists():
            raise RuntimeError(f"Converting {asset_name} did not create safetensors file: {output_path}")
    return output_path


@dataclass(frozen=True, slots=True)
class ModelConfig:
    inter_channels: int
    hidden_channels: int
    filter_channels: int
    n_heads: int
    gin_channels: int | None
    spk_embed_dim: int
    n_layers: int = 6
    kernel_size: int = 3
    p_dropout: float = 0.0
    resblock: Literal["1", "2"] = "1"
    resblock_kernel_sizes: tuple[int, ...] = (3, 7, 11)
    resblock_dilation_sizes: tuple[tuple[int, ...], ...] = ((1, 3, 5), (1, 3, 5), (1, 3, 5))
    upsample_rates: tuple[int, ...] = (12, 10, 2, 2)
    upsample_initial_channel: int = 512
    upsample_kernel_sizes: tuple[int, ...] = (24, 20, 4, 4)


VERSION_CONFIGS: dict[ModelVersion, ModelConfig] = {
    "v2": ModelConfig(192, 192, 768, 2, 256, 109),
    "v3": ModelConfig(256, 256, 1_024, 2, 256, 109),
    "v3.2": ModelConfig(192, 192, 512, 4, None, 0),
    "v3.3": ModelConfig(256, 256, 1_024, 4, None, 0),
}


@lru_cache(maxsize=1)
def chunk_config() -> tuple[int, int, int, int]:
    device = get_device()
    gpu_mem: int | None = None
    if device.type == "cuda":
        idx = device.index if device.index is not None else torch.cuda.current_device()
        gpu_mem = int(torch.cuda.get_device_properties(idx).total_memory / 1024**3)
    if gpu_mem is not None and gpu_mem <= 4:
        return 1, 5, 30, 32
    return (3, 10, 60, 65) if use_half_precision() else (1, 6, 38, 41)


def _validate_finite(weights: dict[str, torch.Tensor], context: str) -> None:
    bad = [k for k, t in weights.items() if t.is_floating_point() and not torch.isfinite(t).all()]
    if bad:
        preview = ", ".join(bad[:10]) + ("" if len(bad) <= 10 else f", ... ({len(bad)} total)")
        raise ValueError(f"{context} contains non-finite tensors: {preview}")


def load_inference_checkpoint(path: Path) -> tuple[dict[str, torch.Tensor], int, ModelVersion]:
    if path.suffix != ".safetensors":
        raise ValueError(f"Inference loading only supports .safetensors files: {path}")
    with safe_open(path, framework="pt", device="cpu") as f:
        metadata = f.metadata()
    if metadata is None:
        raise ValueError(f"Inference checkpoint metadata is missing: {path}")
    sample_rate = int(metadata["sample_rate"])
    if sample_rate != TRAINING_SAMPLE_RATE:
        raise ValueError(f"Unsupported inference checkpoint sample rate: {sample_rate}")
    version = MODEL_VERSION_ADAPTER.validate_python(metadata["version"], strict=True)
    weights = load_file(path)
    _validate_finite(weights, f"Inference checkpoint {path}")
    return weights, TRAINING_SAMPLE_RATE, version


def convert_legacy_inference_checkpoint(path: Path) -> Path:
    target = path.with_suffix(".safetensors")
    if target.exists():
        return target
    raw = torch.load(path, map_location="cpu", weights_only=False)
    if not isinstance(raw, dict) or not isinstance(raw.get("weight"), dict):
        raise TypeError(f"Legacy inference checkpoint must be a dict with weight map: {path}")
    if raw.get("f0") != 1:
        raise ValueError(f"Legacy inference checkpoint must be an f0 model: {path}")
    if raw.get("sr") not in {"48k", "48000", 48_000}:
        raise ValueError(f"Unsupported legacy inference checkpoint sample rate: {raw.get('sr')!r}")
    version_map: dict[object, ModelVersion] = {
        "v2": "v2", 2: "v2", "2": "v2",
        "v3": "v3", 3: "v3", "3": "v3",
        "v3.2": "v3.2", 3.2: "v3.2", "3.2": "v3.2",
    }
    raw_version = raw.get("version")
    if raw_version not in version_map:
        raise ValueError(f"Unsupported legacy inference checkpoint version: {raw_version!r}")
    version = version_map[raw_version]
    cfg = VERSION_CONFIGS[version]
    expected = [
        FILTER_LENGTH // 2 + 1, 32, cfg.inter_channels, cfg.hidden_channels, cfg.filter_channels,
        cfg.n_heads, cfg.n_layers, cfg.kernel_size, cfg.p_dropout, cfg.resblock,
        cfg.resblock_kernel_sizes, cfg.resblock_dilation_sizes, cfg.upsample_rates,
        cfg.upsample_initial_channel, cfg.upsample_kernel_sizes, cfg.spk_embed_dim,
        cfg.gin_channels, TRAINING_SAMPLE_RATE,
    ]
    raw_cfg = raw.get("config")
    if not isinstance(raw_cfg, list):
        raise TypeError("Legacy inference checkpoint config must be a list")
    normalized = [
        tuple(tuple(i) if isinstance(i, list) else i for i in e)
        if isinstance(e, list) and any(isinstance(i, list) for i in e)
        else tuple(e) if isinstance(e, list) else e
        for e in raw_cfg
    ]
    if normalized != expected:
        raise ValueError(f"Legacy inference checkpoint config does not match {version}: {path}")
    raw_info = raw.get("info")
    if isinstance(raw_info, int) and not isinstance(raw_info, bool):
        epoch = raw_info
    elif isinstance(raw_info, str) and (m := re.fullmatch(r"(\d+)(?:epoch)?", raw_info)):
        epoch = int(m.group(1))
    else:
        raise ValueError(f"Invalid legacy inference checkpoint epoch: {raw_info!r}")
    weights: dict[str, torch.Tensor] = {}
    for k, v in raw["weight"].items():
        if not isinstance(v, torch.Tensor):
            raise TypeError(f"Legacy inference checkpoint weight {k!r} is not a tensor")
        weights[k] = v.detach().cpu().float() if v.is_floating_point() else v.detach().cpu()
    _validate_finite(weights, f"Legacy checkpoint {path}")
    save_file(
        weights,
        target,
        metadata={
            "experiment_name": target.stem,
            "sample_rate": str(TRAINING_SAMPLE_RATE),
            "version": version,
            "epoch": str(epoch),
        },
    )
    return target


__all__ = [
    "LEGACY_RVC_REPO_ID",
    "ModelConfig",
    "ModelVersion",
    "PitchMethod",
    "TRAINING_SAMPLE_RATE",
    "VERSION_CONFIGS",
    "autocast",
    "chunk_config",
    "convert_legacy_inference_checkpoint",
    "empty_cache",
    "get_device",
    "hubert_output_layer",
    "is_cuda_oom",
    "load_inference_checkpoint",
    "model_cache_dir",
    "prepare_model",
    "resolve_safetensors_asset",
    "to_half_or_float",
    "use_half_precision",
]
