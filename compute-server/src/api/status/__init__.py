from typing import Any

import torch

from api import gpu, resource
from api.ocr import MODEL as OCR_MODEL
from api.pneuma import models as pneuma_models
from api.sam2.protocol import MODEL_IDS as SAM2_MODEL_IDS
from api.stt.protocol import MODEL_IDS as STT_MODEL_IDS
from api.tracking_3d.protocol import MODEL_IDS as TRACKING_3D_MODEL_IDS
from api.tts.protocol import MODEL_IDS as TTS_MODEL_IDS
from api.video_generation.protocol import MODEL_IDS as VIDEO_GENERATION_MODEL_IDS


def server_status(version: str, git_hash: str) -> dict[str, Any]:
    cuda_available = torch.cuda.is_available()
    devices: list[dict[str, Any]] = [{"id": "cpu", "name": "CPU", "total_memory_bytes": None}]
    if cuda_available:
        for i in range(torch.cuda.device_count()):
            props = torch.cuda.get_device_properties(i)
            devices.append({"id": f"cuda:{i}", "name": props.name, "total_memory_bytes": props.total_memory})
    cuda_selected = gpu.device.startswith("cuda:")
    return {
        "protocol": {"major": 4, "minor": 1},
        "server": {"version": version, "git_hash": git_hash, "git_short_hash": git_hash[:8]},
        "status": "ok",
        "capabilities": [
            *(f"stt:{m}" for m in STT_MODEL_IDS),
            *(f"tts:{m}" for m in TTS_MODEL_IDS),
            *(f"sam2:{m}" for m in SAM2_MODEL_IDS),
            f"ocr:{OCR_MODEL}",
            *(f"pneuma:{m.name}" for m in pneuma_models()),
            *(f"video-generation:{m}" for m in VIDEO_GENERATION_MODEL_IDS if cuda_selected),
            *(f"3dtracking:{m}" for m in TRACKING_3D_MODEL_IDS if m != "MIT-SPARK/VGGT-SLAM" or cuda_selected),
        ],
        "torch": {
            "version": str(torch.__version__),
            "cuda_runtime": torch.version.cuda,
            "cuda_available": cuda_available,
            "devices": devices,
            "selected_device": gpu.device,
        },
        "compute": resource.scheduler.summary(),
    }
