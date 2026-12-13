from api.resource import ResourceProfile
from api.video_generation.minimax_h3.inference import GenerationRequest as H3Request
from api.video_generation.wan.inference import (
    WAN21_MODEL_ID,
    WAN22_MODEL_ID,
    GenerationRequest as WanRequest,
)

GIB = 1024**3
_WAN_PROFILES = {
    WAN21_MODEL_ID: ResourceProfile(20 * GIB, 3 * GIB, 4 * GIB, 7 * GIB),
    WAN22_MODEL_ID: ResourceProfile(24 * GIB, 10 * GIB, 8 * GIB, 14 * GIB),
}
_H3_PROFILES = {
    "bf16": ResourceProfile(120 * GIB, 50 * GIB, 20 * GIB, 20 * GIB),
    "stream": ResourceProfile(120 * GIB, 18 * GIB, 20 * GIB, 6 * GIB),
    "int8": ResourceProfile(64 * GIB, 36 * GIB, 16 * GIB, 12 * GIB),
    "auto": ResourceProfile(0, 50 * GIB, 0, 20 * GIB),
    "hybrid": ResourceProfile(0, 50 * GIB, 0, 20 * GIB),
}


def profile(prepared: H3Request | WanRequest) -> ResourceProfile:
    if isinstance(prepared, WanRequest):
        if prepared.model not in _WAN_PROFILES:
            raise ValueError(f"Unknown Wan model: {prepared.model}")
        return _WAN_PROFILES[prepared.model]
    if prepared.memory not in _H3_PROFILES:
        raise ValueError(f"Unknown MiniMax H3 memory mode: {prepared.memory}")
    return _H3_PROFILES[prepared.memory]
