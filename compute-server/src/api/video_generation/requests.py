import hashlib
from pathlib import Path

import env
import msgspec

from api.media import PcmAudio, atomic_path, decode_audio, encode_wav, raw_audio_bytes
from api.protocol import get_input, get_int, get_number, get_select, get_text, validate_request_inputs
from api.video_generation.catalog import MODELS
from api.video_generation.minimax_h3.config import ReferenceSpec
from api.video_generation.minimax_h3.inference import GenerationRequest as H3Request
from api.video_generation.minimax_h3.lora import DEFAULT_LORA_WEIGHT_NAME, SKETCH_LORA_ID
from api.video_generation.protocol import GenerationRequest, MediaValue, ModelInfo
from api.video_generation.wan.inference import (
    WAN21_FRAME_RATE, WAN21_FRAMES, WAN21_MODEL_ID,
    WAN22_FRAME_RATE, WAN22_FRAMES, WAN22_MODEL_ID,
    GenerationRequest as WanRequest,
)

MAXIMUM_REQUEST_MEDIA_BYTES = 512 * 1024 * 1024
type PreparedRequest = H3Request | WanRequest
_MODELS_BY_ID: dict[str, ModelInfo] = {m.id: m for m in MODELS}
_DEFAULT_EXT = {"image": ".png", "video": ".mp4", "audio": ".wav"}


def validate_inputs(request: GenerationRequest) -> None:
    if (model := _MODELS_BY_ID.get(request.model)) is None:
        raise ValueError(f"Unknown video-generation model {request.model}")
    validate_request_inputs(model.inputs, request.inputs, strip_required_text=True, check_number_step=True, require_all_visible=True)
    total = sum(len(raw_audio_bytes(item.data)) for v in request.inputs.values() if isinstance(v, MediaValue) for item in v.items)
    if total > MAXIMUM_REQUEST_MEDIA_BYTES:
        raise ValueError("Video-generation media exceeds the 512 MiB request limit")


def request_digest(request: GenerationRequest) -> str:
    payload = request.model_dump(mode="python")
    for val in payload["inputs"].values():
        if val["kind"] != "media":
            continue
        for item in val["items"]:
            raw = item["data"]
            data = raw if isinstance(raw, bytes) else raw["data"]
            digest = {"sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)}
            if isinstance(raw, bytes) or raw["kind"] == "encoded":
                item["data"] = digest
            else:
                raw["data"] = digest
    return hashlib.sha256(msgspec.msgpack.encode(payload)).hexdigest()


def stage_media(request: GenerationRequest, directory: Path) -> dict[str, list[Path]]:
    staged: dict[str, list[Path]] = {}
    for key, val in request.inputs.items():
        if not isinstance(val, MediaValue):
            continue
        paths = []
        for idx, item in enumerate(val.items):
            data = raw_audio_bytes(item.data)
            digest = hashlib.sha256(data).hexdigest()
            raw_suffix = Path(item.filename).suffix.lower()
            suffix = raw_suffix if 1 < len(raw_suffix) <= 10 and raw_suffix[1:].isalnum() else _DEFAULT_EXT[item.kind]
            if isinstance(item.data, PcmAudio):
                rate, samples = decode_audio(item.data, layout="mono" if item.data.channels == 1 else "stereo")
                data, suffix = encode_wav(samples.T, rate), ".wav"
            path = directory / f"{key}-{idx}-{digest}{suffix}"
            if not path.is_file() or path.stat().st_size != len(data):
                with atomic_path(path) as tmp:
                    tmp.write_bytes(data)
            paths.append(path)
        staged[key] = paths
    return staged


def _cache_dir(request: GenerationRequest) -> Path:
    directory = env.video_generation_cache_root() / request_digest(request)
    directory.mkdir(parents=True, exist_ok=True)
    return directory


def parse_wan_request(request: GenerationRequest) -> WanRequest:
    inp = request.inputs
    directory = _cache_dir(request)
    w, h = (int(p) for p in get_select(inp, "resolution").split("x", 1))
    is_21 = request.model == WAN21_MODEL_ID
    workflow = "t2v" if is_21 else get_select(inp, "workflow")
    frames, fps = (WAN21_FRAMES, WAN21_FRAME_RATE) if is_21 else (WAN22_FRAMES, WAN22_FRAME_RATE)
    return WanRequest(
        model=request.model, workflow=workflow, prompt=get_text(inp, "prompt"),
        negative_prompt=get_text(inp, "negative_prompt"), output=directory / "output.mp4",
        width=w, height=h, frames=frames, frame_rate=fps,
        steps=get_int(inp, "steps"), guidance_scale=float(get_number(inp, "guidance_scale")),
        seed=get_int(inp, "seed"),
        image=stage_media(request, directory)["first_frame"][0] if workflow == "i2v" else None,
    )


def parse_h3_request(request: GenerationRequest) -> H3Request:
    inp = request.inputs
    workflow = get_select(inp, "workflow")
    sketch = request.model.endswith("Looping-Sketch-Anime")
    if sketch and workflow == "ref2va":
        raise ValueError("The Sketch LoRA does not support ref2va")
    res = get_select(inp, "resolution")
    w, h = (get_int(inp, "width"), get_int(inp, "height")) if res == "custom" else tuple(int(p) for p in res.split("x", 1))
    directory = _cache_dir(request)
    staged = stage_media(request, directory)
    references: tuple[ReferenceSpec, ...] = ()
    image = last_image = None
    if workflow == "fl2va":
        first, last = get_input(inp, "first_frame", MediaValue).items, get_input(inp, "last_frame", MediaValue).items
        if not first and not last:
            raise ValueError("fl2va requires a first frame, a last frame, or both")
        image = str(staged["first_frame"][0]) if first else None
        last_image = str(staged["last_frame"][0]) if last else None
    elif workflow == "ref2va":
        references = tuple(
            ReferenceSpec(v.kind, str(p))
            for v, p in zip(get_input(inp, "references", MediaValue).items, staged["references"], strict=True)
        )
    quant = get_select(inp, "quantization")
    memory = "int8" if quant == "int8" else {"normal": "auto", "low_vram": "stream"}[get_select(inp, "memory")]
    result = H3Request(
        workflow=workflow, prompt=get_text(inp, "prompt"), output=directory / "output.mp4",
        duration=get_number(inp, "duration"), width=w, height=h, steps=get_int(inp, "steps"), seed=get_int(inp, "seed"),
        attention=get_select(inp, "attention"), memory=memory, checkpoint=directory / "latents.safetensors",
        lora=SKETCH_LORA_ID if sketch else None, lora_weight_name=DEFAULT_LORA_WEIGHT_NAME if sketch else None,
        lora_scale=float(get_number(inp, "lora_scale")) if sketch else 1.0,
        image=image, last_image=last_image, references=references,
    )
    result.validate()
    return result


def prepare_request(request: GenerationRequest) -> PreparedRequest:
    validate_inputs(request)
    return parse_wan_request(request) if request.model in {WAN21_MODEL_ID, WAN22_MODEL_ID} else parse_h3_request(request)


def parse_request(request: GenerationRequest) -> H3Request:
    validate_inputs(request)
    if request.model in {WAN21_MODEL_ID, WAN22_MODEL_ID}:
        raise ValueError("parse_request only accepts MiniMax H3 models")
    return parse_h3_request(request)
