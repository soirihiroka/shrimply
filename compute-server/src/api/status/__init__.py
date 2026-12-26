from pathlib import Path
from typing import Any

from huggingface_hub.constants import HF_HUB_CACHE
import torch

from api import gpu, resource
from api.face import landmarker
from api.ocr import (
    DETECTOR as OCR_DETECTOR,
    DETECTOR_REVISION as OCR_DETECTOR_REVISION,
    MODEL as OCR_MODEL,
    RECOGNIZER as OCR_RECOGNIZER,
    RECOGNIZER_REVISION as OCR_RECOGNIZER_REVISION,
)
from api.pneuma import models as pneuma_models
from api.sam2.protocol import MODEL_IDS as SAM2_MODEL_IDS
from api.stt.protocol import MODEL_IDS as STT_MODEL_IDS
from api.tracking_3d.protocol import MODEL_IDS as TRACKING_3D_MODEL_IDS
from api.tts.protocol import MODEL_IDS as TTS_MODEL_IDS
from api.tts.yukkuri.synth import WEIGHTS_PATH as YUKKURI_WEIGHTS_PATH
from api.video_generation.protocol import MODEL_IDS as VIDEO_GENERATION_MODEL_IDS
import env

_INDEX_TTS_SHARED_REPOS = (
    "facebook/w2v-bert-2.0",
    "funasr/campplus",
    "nvidia/bigvgan_v2_22khz_80band_256x",
)
_VGGT_SALAD_CKPT = Path.home() / ".cache" / "huggingface" / "dino_salad.ckpt"
_QWEN_ASR_ALIGNER_REPO = "Qwen/Qwen3-ForcedAligner-0.6B"
_WEIGHT_SUFFIXES = (".safetensors", ".bin", ".pt", ".pth", ".onnx")


def _snapshot_has_weights(snapshot: Path) -> bool:
    return any(
        entry.suffix in _WEIGHT_SUFFIXES
        for entry in snapshot.rglob("*")
        if entry.is_file() or entry.is_symlink()
    )


def _hf_repo_cached(
    repo_id: str,
    cache_dir: str | Path | None = None,
    required_file: str | None = None,
    revision: str | None = None,
) -> bool:
    root = Path(cache_dir) if cache_dir else Path(HF_HUB_CACHE)
    snapshots = root / f"models--{repo_id.replace('/', '--')}" / "snapshots"
    if not snapshots.is_dir():
        return False
    candidates = [snapshots / revision] if revision else list(snapshots.iterdir())
    for snapshot in candidates:
        if not snapshot.is_dir():
            continue
        if required_file is not None:
            if (snapshot / required_file).exists() and _snapshot_has_weights(snapshot):
                return True
        elif _snapshot_has_weights(snapshot):
            return True
    return False


def _video_generation_installed(model_id: str) -> bool:
    h3_cache = env.minimax_h3_cache_directory()
    if model_id == "MiniMaxAI/MiniMax-H3":
        return _hf_repo_cached(model_id, cache_dir=h3_cache, required_file="model_index.json")
    if model_id == "Inner-Reflections/MiniMax-H3-Looping-Sketch-Anime":
        return _hf_repo_cached("MiniMaxAI/MiniMax-H3", cache_dir=h3_cache, required_file="model_index.json") and _hf_repo_cached(model_id)
    return _hf_repo_cached(model_id, required_file="model_index.json")


def _tts_installed(model_id: str) -> bool:
    if model_id == "shrimply/open-yukkuri":
        return YUKKURI_WEIGHTS_PATH.is_file()
    if model_id == "IndexTeam/IndexTTS-2":
        return all(_hf_repo_cached(r) for r in ("IndexTeam/IndexTTS-2", "amphion/MaskGCT", *_INDEX_TTS_SHARED_REPOS))
    if model_id == "IndexTeam/IndexTTS-2.5":
        return all(_hf_repo_cached(r) for r in ("IndexTeam/IndexTTS-2.5", *_INDEX_TTS_SHARED_REPOS))
    return _hf_repo_cached(model_id)


def _stt_installed(model_id: str) -> bool:
    if model_id == "Qwen/Qwen3-ASR-0.6B-hf":
        return _hf_repo_cached(model_id) and _hf_repo_cached(_QWEN_ASR_ALIGNER_REPO)
    return _hf_repo_cached(model_id)


def _tracking_3d_installed(model_id: str) -> bool:
    if model_id == "colmap":
        return True
    if model_id == "MIT-SPARK/VGGT-SLAM":
        return _hf_repo_cached("facebook/VGGT-1B", required_file="model.pt") and _VGGT_SALAD_CKPT.is_file()
    return _hf_repo_cached(model_id)


def _ocr_installed() -> bool:
    return _hf_repo_cached(OCR_DETECTOR, revision=OCR_DETECTOR_REVISION) and _hf_repo_cached(OCR_RECOGNIZER, revision=OCR_RECOGNIZER_REVISION)


def server_status(version: str, git_hash: str) -> dict[str, Any]:
    cuda_available = torch.cuda.is_available()
    devices: list[dict[str, Any]] = [
        {"id": "cpu", "name": "CPU", "total_memory_bytes": None},
        *(
            {"id": f"cuda:{i}", "name": (p := torch.cuda.get_device_properties(i)).name, "total_memory_bytes": p.total_memory}
            for i in (range(torch.cuda.device_count()) if cuda_available else ())
        ),
    ]
    cuda = gpu.device.startswith("cuda:")
    pneuma = pneuma_models()
    installed_capabilities = [
        *(f"stt:{m}" for m in STT_MODEL_IDS if _stt_installed(m)),
        *(f"tts:{m}" for m in TTS_MODEL_IDS if _tts_installed(m)),
        *(f"sam2:{m}" for m in SAM2_MODEL_IDS if _hf_repo_cached(m)),
        *([landmarker.CAPABILITY] if landmarker.WEIGHTS.is_file() else []),
        *([f"ocr:{OCR_MODEL}"] if _ocr_installed() else []),
        *(f"pneuma:{m.name}" for m in pneuma),
        *(f"video-generation:{m}" for m in VIDEO_GENERATION_MODEL_IDS if cuda and _video_generation_installed(m)),
        *(f"3dtracking:{m}" for m in TRACKING_3D_MODEL_IDS if (m != "MIT-SPARK/VGGT-SLAM" or cuda) and _tracking_3d_installed(m)),
    ]
    return {
        "protocol": {"major": 4, "minor": 1},
        "server": {"version": version, "git_hash": git_hash, "git_short_hash": git_hash[:8]},
        "status": "ok",
        "capabilities": [
            *(f"stt:{m}" for m in STT_MODEL_IDS),
            *(f"tts:{m}" for m in TTS_MODEL_IDS),
            *(f"sam2:{m}" for m in SAM2_MODEL_IDS),
            landmarker.CAPABILITY,
            f"ocr:{OCR_MODEL}",
            *(f"pneuma:{m.name}" for m in pneuma),
            *(f"video-generation:{m}" for m in VIDEO_GENERATION_MODEL_IDS if cuda),
            *(f"3dtracking:{m}" for m in TRACKING_3D_MODEL_IDS if m != "MIT-SPARK/VGGT-SLAM" or cuda),
        ],
        "installed_capabilities": installed_capabilities,
        "torch": {
            "version": str(torch.__version__), "cuda_runtime": torch.version.cuda,
            "cuda_available": cuda_available, "devices": devices, "selected_device": gpu.device,
        },
        "compute": resource.scheduler.summary(),
    }
