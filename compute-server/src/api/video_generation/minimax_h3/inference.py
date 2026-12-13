from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, datetime
from fractions import Fraction
import gc
import hashlib
import json
import os
from pathlib import Path
import shutil
import time
import types
from typing import Any, TypedDict

import env
from pydantic import BaseModel, ConfigDict
import torch

from api.video_generation.protocol import WorkerState
from .config import MODEL_ID, ReferenceSpec, align_num_frames, validate_canvas, validate_references

_TRANSFORMER_SKIP = [
    "proj_in", "audio_proj_in", "context_embedder", "time_embedder",
    "time_proj", "token_refiner", "norm_out", "proj_out", "audio_proj_out",
]
_TEXT_ENCODER_SKIP = ["model.visual", "model.language_model.embed_tokens", "model.language_model.norm", "lm_head"]


class _StrictModel(BaseModel):
    model_config = ConfigDict(extra="forbid", strict=True)


class ManifestDuration(_StrictModel):
    numerator: int
    denominator: int


class ManifestReference(_StrictModel):
    kind: str
    source: str


class RequestManifest(_StrictModel):
    workflow: str
    prompt: str
    duration: ManifestDuration
    width: int
    height: int
    steps: int
    seed: int
    model: str
    lora: str | None
    lora_weight_name: str | None
    lora_scale: float
    image: str | None
    last_image: str | None
    references: list[ManifestReference]


class CheckpointStatus(_StrictModel):
    stage: str
    updated_at: datetime
    checkpoint_path: str | None = None
    output: str | None = None
    conditioning_checkpoint: str | None = None
    decode_elapsed_seconds: float | None = None


class ConditioningState(TypedDict):
    prompt_embeds: torch.Tensor
    text_token_tags: torch.Tensor
    condition_latents: list[torch.Tensor]
    height: int
    width: int
    num_frames: int
    keyframe_anchors: tuple[str, ...]


class GenerationOutput(TypedDict, total=False):
    output: str
    checkpoint: str
    sampling_rate: int
    decode_elapsed_seconds: float
    peak_gpu_memory_gib: float
    frames: int
    duration: Fraction
    attention: str
    memory: str
    resumed: bool
    elapsed_seconds: float
    generation_elapsed_seconds: float
    generation_peak_gpu_memory_gib: float


@dataclass(frozen=True)
class GenerationRequest:
    workflow: str
    prompt: str
    output: Path
    duration: Fraction = Fraction(5)
    width: int = 768
    height: int = 768
    steps: int = 30
    seed: int = 42
    model: str = MODEL_ID
    attention: str = "auto"
    memory: str = "auto"
    checkpoint: Path | None = None
    restart: bool = False
    lora: str | None = None
    lora_weight_name: str | None = None
    lora_scale: float = 1.0
    image: str | None = None
    last_image: str | None = None
    references: tuple[ReferenceSpec, ...] = ()

    def validate(self) -> None:
        if self.workflow not in {"t2va", "fl2va", "ref2va"}:
            raise ValueError(f"unknown workflow: {self.workflow}")
        if not self.prompt.strip():
            raise ValueError("prompt cannot be empty")
        if self.steps < 2:
            raise ValueError("steps must be at least 2 scheduler points")
        if self.memory not in {"auto", "bf16", "hybrid", "stream", "int8"}:
            raise ValueError("memory must be auto, bf16, hybrid, stream, or int8")
        if not 0 <= self.lora_scale <= 4:
            raise ValueError("LoRA scale must be between 0 and 4")
        validate_canvas(self.width, self.height)
        align_num_frames(self.duration)
        if self.workflow == "fl2va" and not (self.image or self.last_image):
            raise ValueError("fl2va requires --image and/or --last-image")
        if self.workflow == "ref2va":
            validate_references(list(self.references))


def _transformer_name(workflow: str) -> str:
    return "transformer_ref" if workflow == "ref2va" else "transformer"


def _configure_attention(pipe: Any, attention: str) -> str:
    if attention == "default":
        return "default"
    if attention not in {"auto", "flash3"}:
        raise ValueError("attention must be auto, flash3, or default")
    transformer = getattr(pipe, "transformer", None) or getattr(pipe, "transformer_ref", None)
    if transformer is None or not hasattr(transformer, "set_attention_backend"):
        raise TypeError("MiniMax H3 pipeline has no attention transformer")
    try:
        transformer.set_attention_backend("_flash_3_hub")
        return "flash3"
    except Exception:
        if attention == "flash3":
            raise
        return "default"


def _build_references(specs: tuple[ReferenceSpec, ...]) -> list[Any]:
    from api.media import decode_audio, load_image
    from diffusers.modular_pipelines.minimax_h3 import (
        MiniMaxH3AudioReference, MiniMaxH3ImageReference, MiniMaxH3VideoReference,
    )

    refs: list[Any] = []
    for spec in specs:
        if spec.kind == "image":
            refs.append(MiniMaxH3ImageReference(image=load_image(spec.source)))
        elif spec.kind == "video":
            refs.append(MiniMaxH3VideoReference.from_file(spec.source))
        elif spec.kind == "audio":
            rate, samples = decode_audio(Path(spec.source), layout="stereo")
            refs.append(MiniMaxH3AudioReference(audio=torch.from_numpy(samples), sample_rate=rate))
        else:
            raise ValueError(f"Unsupported MiniMax H3 reference: {spec.kind}")
    return refs


def _request_manifest(r: GenerationRequest) -> RequestManifest:
    return RequestManifest(
        workflow=r.workflow, prompt=r.prompt,
        duration=ManifestDuration(numerator=r.duration.numerator, denominator=r.duration.denominator),
        width=r.width, height=r.height, steps=r.steps, seed=r.seed, model=r.model,
        lora=r.lora, lora_weight_name=r.lora_weight_name, lora_scale=r.lora_scale,
        image=r.image, last_image=r.last_image,
        references=[ManifestReference(kind=x.kind, source=x.source) for x in r.references],
    )


def _manifest_signature(manifest: RequestManifest) -> str:
    raw = json.dumps(manifest.model_dump(mode="json"), sort_keys=True, separators=(",", ":")).encode()
    return hashlib.sha256(raw).hexdigest()


def _write_status(checkpoint: Path, stage: str, **fields: Any) -> None:
    path = checkpoint.with_suffix(checkpoint.suffix + ".status.json")
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f".{path.name}.{os.getpid()}.tmp")
    try:
        tmp.write_text(CheckpointStatus(stage=stage, updated_at=datetime.now(UTC), **fields).model_dump_json(indent=2, exclude_none=True) + "\n")
        os.replace(tmp, path)
    finally:
        tmp.unlink(missing_ok=True)


def _save_safetensors(
    checkpoint: Path, request: GenerationRequest, stage: str,
    tensors: dict[str, torch.Tensor], extra_metadata: dict[str, str] | None = None,
) -> None:
    from safetensors.torch import save_file

    checkpoint.parent.mkdir(parents=True, exist_ok=True)
    tmp = checkpoint.with_name(f".{checkpoint.name}.{os.getpid()}.tmp")
    manifest = _request_manifest(request)
    metadata = {"stage": stage, "manifest": manifest.model_dump_json(), "signature": _manifest_signature(manifest), **(extra_metadata or {})}
    try:
        save_file({k: v.detach().to("cpu").contiguous() for k, v in tensors.items()}, str(tmp), metadata=metadata)
        os.replace(tmp, checkpoint)
    finally:
        tmp.unlink(missing_ok=True)
    _write_status(checkpoint, stage, checkpoint_path=str(checkpoint))


def _load_safetensors(
    checkpoint: Path, expected_stage: str, expected_request: GenerationRequest | None = None
) -> tuple[dict[str, torch.Tensor], dict[str, str], RequestManifest]:
    from safetensors import safe_open
    from safetensors.torch import load_file

    if not checkpoint.is_file():
        raise FileNotFoundError(f"{expected_stage} checkpoint not found: {checkpoint}")
    with safe_open(checkpoint, framework="pt", device="cpu") as handle:
        metadata = handle.metadata() or {}
    if metadata.get("stage") != expected_stage:
        raise ValueError(f"checkpoint is not a completed {expected_stage} state: {checkpoint}")
    manifest = RequestManifest.model_validate_json(metadata.get("manifest", "{}"))
    signature = metadata.get("signature")
    if signature != _manifest_signature(manifest):
        raise ValueError(f"checkpoint metadata signature is invalid: {checkpoint}")
    if expected_request is not None and signature != _manifest_signature(_request_manifest(expected_request)):
        raise ValueError(f"checkpoint belongs to different generation arguments: {checkpoint}; use --restart to replace it")
    return load_file(checkpoint, device="cpu"), metadata, manifest


def _save_latent_checkpoint(checkpoint: Path, request: GenerationRequest, latents: torch.Tensor, audio_latents: torch.Tensor) -> None:
    _save_safetensors(checkpoint, request, "denoised", {"latents": latents, "audio_latents": audio_latents})


def _load_latent_checkpoint(checkpoint: Path, expected_request: GenerationRequest | None = None) -> tuple[torch.Tensor, torch.Tensor, RequestManifest]:
    tensors, _, manifest = _load_safetensors(checkpoint, "denoised", expected_request)
    return tensors["latents"], tensors["audio_latents"], manifest


def _save_conditioning_checkpoint(checkpoint: Path, request: GenerationRequest, values: ConditioningState) -> None:
    cond = values["condition_latents"]
    tensors = {
        "prompt_embeds": values["prompt_embeds"], "text_token_tags": values["text_token_tags"],
        **{f"condition_latents.{i}": lat for i, lat in enumerate(cond)},
    }
    _save_safetensors(
        checkpoint, request, "conditioned", tensors,
        {
            "height": str(values["height"]), "width": str(values["width"]),
            "num_frames": str(values.get("num_frames") or align_num_frames(request.duration)),
            "keyframe_anchors": json.dumps(list(values["keyframe_anchors"])),
            "condition_count": str(len(cond)),
        },
    )


def _load_conditioning_checkpoint(checkpoint: Path, request: GenerationRequest) -> ConditioningState:
    tensors, meta, _ = _load_safetensors(checkpoint, "conditioned", request)
    anchors = json.loads(meta["keyframe_anchors"])
    if not isinstance(anchors, list) or not all(isinstance(a, str) for a in anchors):
        raise ValueError("conditioning checkpoint has invalid keyframe anchors")
    return {
        "prompt_embeds": tensors["prompt_embeds"],
        "text_token_tags": tensors["text_token_tags"],
        "condition_latents": [tensors[f"condition_latents.{i}"] for i in range(int(meta["condition_count"]))],
        "height": int(meta["height"]),
        "width": int(meta["width"]),
        "num_frames": align_num_frames(request.duration) if meta.get("num_frames") in {None, "None"} else int(meta["num_frames"]),
        "keyframe_anchors": tuple(anchors),
    }


def _enable_disk_groups(module: torch.nn.Module, path: Path) -> None:
    from diffusers.hooks import apply_group_offloading

    marker = path / ".complete"
    if path.exists() and not marker.is_file():
        shutil.rmtree(path)
    path.mkdir(parents=True, exist_ok=True)
    apply_group_offloading(
        module, onload_device="cuda", offload_device="cpu", offload_type="block_level",
        num_blocks_per_group=1, use_stream=False, offload_to_disk_path=str(path),
    )
    marker.write_text("MiniMax H3 disk group cache ready\n")


def _setup_text_encoder_disk_offload(text_encoder: Any, *, include_visual: bool) -> None:
    rev = getattr(text_encoder.config, "_commit_hash", None) or "current"
    root = env.minimax_h3_disk_offload_cache_root() / rev / "text_encoder"
    print(f"Preparing disk-backed conditioner groups in {root}", flush=True)
    lm = text_encoder.model.language_model
    _enable_disk_groups(lm.embed_tokens, root / "embed_tokens")
    _enable_disk_groups(lm, root / "language_model")
    if include_visual:
        _enable_disk_groups(text_encoder.model.visual, root / "visual")


class _OffloadEveryResidentComponent:
    def __call__(self, hooks: list[Any], *_args: Any) -> list[Any]:
        return list(hooks)


def _make_transformer_offload_destructive(manager: Any, transformer: Any) -> None:
    for hook in manager.model_hooks or []:
        if hook.model is transformer:
            hook.offload = types.MethodType(lambda self: self.model.to_empty(device="cpu"), hook)
            return
    raise RuntimeError("ComponentsManager did not attach an offload hook to the H3 transformer")


def _pop_decode_blocks(blocks: Any) -> list[tuple[str, Any]]:
    return [(n, blocks.sub_blocks.pop(n)) for n in [k for k in blocks.sub_blocks if k == "decode" or k.startswith("decode.")]]


def _replace_blocks(pipe: Any, names: tuple[str, ...]) -> None:
    from diffusers.modular_pipelines.modular_pipeline import SequentialPipelineBlocks

    selected: dict[str, Any] = {}
    for req in names:
        if req in pipe._blocks.sub_blocks:
            selected[req] = pipe._blocks.sub_blocks[req]
        else:
            prefix = req + "."
            for actual, block in pipe._blocks.sub_blocks.items():
                if actual.startswith(prefix):
                    selected[actual.removeprefix(prefix)] = block
    if not selected:
        raise KeyError(f"none of the requested pipeline stages exist: {names}")
    pipe._blocks = SequentialPipelineBlocks.from_blocks_dict(selected)


def _open_pipeline(model: str, workflow: str, cache_dir: str | None, *, managed: bool = False) -> tuple[Any, Any]:
    from diffusers import ModularPipeline
    from diffusers.modular_pipelines.components_manager import ComponentsManager

    manager = ComponentsManager() if managed else None
    kwargs: dict[str, Any] = {"workflow": workflow, "cache_dir": cache_dir}
    if manager is not None:
        kwargs["components_manager"] = manager
    pipe = ModularPipeline.from_pretrained(model, **kwargs)
    if pipe is None:
        raise RuntimeError(f"Could not load MiniMax H3 pipeline {model}")
    return pipe, manager


def _load_expected_components(pipe: Any) -> None:
    pipe.load_components(names=list(dict.fromkeys(s.name for s in pipe._blocks.expected_components if s.name is not None)), dtype=torch.bfloat16)


def _apply_lora(transformer: Any, request: GenerationRequest) -> None:
    if not request.lora:
        return
    from .lora import load_lora

    converted = load_lora(transformer, request.lora, request.lora_scale, request.lora_weight_name, workflow=request.workflow)
    print(f"Loaded LoRA {converted} at scale {request.lora_scale:g}", flush=True)


def _load_or_quantize(cls: Any, model_id: str, subfolder: str, cache_dir: str | None, quant_cache: Path, quant_cfg: Any) -> Any:
    marker = quant_cache / ".complete"
    if marker.is_file() and (quant_cache / "config.json").is_file():
        print(f"Loading persisted int8 {subfolder} from {quant_cache}", flush=True)
        return cls.from_pretrained(quant_cache, dtype=torch.bfloat16, low_cpu_mem_usage=True)
    print(f"Quantizing {subfolder}; this component will be persisted after conversion", flush=True)
    comp = cls.from_pretrained(model_id, subfolder=subfolder, cache_dir=cache_dir, dtype=torch.bfloat16, quantization_config=quant_cfg, low_cpu_mem_usage=True)
    quant_cache.mkdir(parents=True, exist_ok=True)
    comp.save_pretrained(quant_cache, safe_serialization=True)
    marker.write_text("MiniMax H3 int8 component ready\n")
    print(f"Persisted int8 {subfolder} to {quant_cache}", flush=True)
    return comp


def _build_offloaded_pipeline(request: GenerationRequest, cache_dir: str | None, *, quantize: bool) -> Any:
    from diffusers import MiniMaxH3Transformer3DModel, TorchAoConfig
    from diffusers.hooks import apply_group_offloading
    from torchao.quantization import Int8WeightOnlyConfig
    from transformers import Qwen3VLForConditionalGeneration, TorchAoConfig as TfTorchAoConfig

    pipe, _ = _open_pipeline(request.model, request.workflow, cache_dir)
    t_name = _transformer_name(request.workflow)
    if quantize:
        qroot = env.minimax_h3_quantized_cache_root()
        transformer = _load_or_quantize(MiniMaxH3Transformer3DModel, request.model, t_name, cache_dir, qroot / t_name, TorchAoConfig(Int8WeightOnlyConfig(version=2), modules_to_not_convert=_TRANSFORMER_SKIP))
        text_encoder = _load_or_quantize(Qwen3VLForConditionalGeneration, request.model, "text_encoder", cache_dir, qroot / "text_encoder", TfTorchAoConfig(Int8WeightOnlyConfig(version=2), modules_to_not_convert=_TEXT_ENCODER_SKIP))
    else:
        transformer = MiniMaxH3Transformer3DModel.from_pretrained(request.model, subfolder=t_name, cache_dir=cache_dir, dtype=torch.bfloat16, low_cpu_mem_usage=True)
        text_encoder = Qwen3VLForConditionalGeneration.from_pretrained(request.model, subfolder="text_encoder", cache_dir=cache_dir, dtype=torch.bfloat16, low_cpu_mem_usage=True)
    if transformer is None or text_encoder is None:
        raise RuntimeError("Could not load MiniMax H3 transformer or text encoder")
    pipe.update_components(**{t_name: transformer, "text_encoder": text_encoder})
    pipe.load_components(dtype=torch.bfloat16)
    _apply_lora(transformer, request)
    transformer.requires_grad_(False)
    text_encoder.requires_grad_(False)
    cuda, cpu = torch.device("cuda"), torch.device("cpu")
    transformer.enable_group_offload(onload_device=cuda, offload_device=cpu, offload_type="block_level", num_blocks_per_group=1, use_stream=quantize)
    apply_group_offloading(text_encoder.model, onload_device=cuda, offload_device=cpu, offload_type="leaf_level", use_stream=quantize)
    pipe.vae.enable_group_offload(onload_device=cuda, offload_device=cpu, offload_type="leaf_level", use_stream=False)
    return pipe


def _build_hybrid_pipeline(request: GenerationRequest, cache_dir: str | None) -> Any:
    pipe, manager = _open_pipeline(request.model, request.workflow, cache_dir, managed=True)
    decode_blocks = _pop_decode_blocks(pipe._blocks)
    _load_expected_components(pipe)
    for name, block in decode_blocks:
        pipe._blocks.sub_blocks[name] = block
    transformer = getattr(pipe, _transformer_name(request.workflow))
    _apply_lora(transformer, request)
    if request.workflow != "t2va":
        pipe.vae.decoder.to_empty(device="cpu")
        pipe.vae.post_quant_conv.to_empty(device="cpu")
    _setup_text_encoder_disk_offload(pipe.text_encoder, include_visual=(request.workflow != "t2va"))
    manager.enable_auto_cpu_offload(device="cuda", offload_strategy=_OffloadEveryResidentComponent())
    _make_transformer_offload_destructive(manager, transformer)
    return pipe


def _release_pipeline(pipe: Any) -> None:
    for comp in getattr(pipe, "components", {}).values():
        if isinstance(comp, torch.nn.Module):
            try:
                comp.to_empty(device="cpu")
            except (AttributeError, RuntimeError):
                pass
    del pipe
    gc.collect()
    torch.cuda.empty_cache()


def _release_generation_pipeline(pipe: Any, workflow: str) -> None:
    transformer = getattr(pipe, _transformer_name(workflow), None)
    if isinstance(transformer, torch.nn.Module):
        first = next(transformer.parameters(), None)
        if first is not None and first.device.type == "cuda":
            transformer.to_empty(device="cpu")
    del pipe
    gc.collect()
    torch.cuda.empty_cache()


def _build_decode_pipeline(model: str, workflow: str, cache_dir: str | None) -> Any:
    from diffusers.modular_pipelines.modular_pipeline import SequentialPipelineBlocks

    pipe, _ = _open_pipeline(model, workflow, cache_dir)
    decode_blocks = _pop_decode_blocks(pipe._blocks)
    if not decode_blocks:
        raise RuntimeError("MiniMax H3 workflow has no decode blocks")
    pipe._blocks = SequentialPipelineBlocks.from_blocks_dict({n.removeprefix("decode."): b for n, b in decode_blocks})
    pipe.load_components(names=["vae", "audio_vae", "video_processor"], dtype={"vae": torch.float32, "audio_vae": torch.float32})
    pipe.vae.encoder.to_empty(device="cpu")
    pipe.vae.quant_conv.to_empty(device="cpu")
    pipe.vae.post_quant_conv.to("cuda")
    offload = env.minimax_h3_decode_offload()
    if offload == "auto":
        offload = "gpu" if torch.cuda.mem_get_info()[0] >= 32 * 2**30 else "disk"
    if offload == "gpu":
        print("Loading the video decoder onto the GPU", flush=True)
        pipe.vae.decoder.to("cuda")
        first_enc = next(pipe.vae.encoder.parameters())
        first_enc.data = torch.empty_like(first_enc, device="cuda")
    else:
        rev = getattr(pipe.vae.config, "_commit_hash", None) or "current"
        root = env.minimax_h3_disk_offload_cache_root() / rev / "decode"
        print(f"Preparing disk-backed video decoder groups in {root}", flush=True)
        _enable_disk_groups(pipe.vae.decoder, root / "video_vae")
    pipe.audio_vae.to("cuda")
    return pipe


def decode_checkpoint(
    checkpoint: Path, output: Path, model: str = MODEL_ID, progress: Callable[[str, WorkerState], None] | None = None
) -> GenerationOutput:
    from api.media import encode_video
    from diffusers.modular_pipelines.modular_pipeline import PipelineState

    started = time.monotonic()
    latents, audio_latents, manifest = _load_latent_checkpoint(checkpoint)
    _write_status(checkpoint, "decoding", output=str(output))
    if progress is not None:
        progress("Decoding and muxing audio-video…", "decoding")
    pipe = _build_decode_pipeline(model, manifest.workflow, env.minimax_h3_cache_directory())
    state = PipelineState()
    state.set("latents", latents.to("cuda"))
    state.set("audio_latents", audio_latents.to("cuda"))
    state.set("output_type", "np")
    results = pipe(state=state, output=["videos", "audio", "sampling_rate"])
    samples = results["audio"][0].detach()
    if samples.shape[0] not in (1, 2):
        samples = samples.T
    if samples.shape[0] == 1:
        samples = samples.expand(2, -1)
    if samples.dtype == torch.int16:
        samples = samples.float() / 32768
    rate = int(results["sampling_rate"])
    encode_video(output, results["videos"][0], 24, torch.cuda.current_device(), audio=(rate, samples.float().cpu().numpy()))
    elapsed = time.monotonic() - started
    _write_status(checkpoint, "complete", decode_elapsed_seconds=elapsed)
    return {
        "output": str(output), "checkpoint": str(checkpoint), "sampling_rate": rate,
        "decode_elapsed_seconds": elapsed, "peak_gpu_memory_gib": torch.cuda.max_memory_allocated() / 2**30,
    }


def build_pipeline(request: GenerationRequest) -> tuple[Any, str, str]:
    cache_dir = env.minimax_h3_cache_directory()
    memory = ("hybrid" if torch.cuda.mem_get_info()[0] >= 70 * 2**30 else "stream") if request.memory == "auto" else request.memory
    if memory in {"int8", "stream"}:
        pipe = _build_offloaded_pipeline(request, cache_dir, quantize=(memory == "int8"))
    elif memory == "hybrid":
        pipe = _build_hybrid_pipeline(request, cache_dir)
    else:
        pipe, manager = _open_pipeline(request.model, request.workflow, cache_dir, managed=True)
        pipe.load_components(dtype=torch.bfloat16)
        _apply_lora(getattr(pipe, _transformer_name(request.workflow)), request)
        manager.enable_auto_cpu_offload(device="cuda", memory_reserve_margin="12GB")
    return pipe, _configure_attention(pipe, request.attention), memory


def generate(
    request: GenerationRequest, progress: Callable[[str, WorkerState], None] | None = None, decode_output: bool = True
) -> GenerationOutput:
    from api.media import load_image
    from diffusers.modular_pipelines.modular_pipeline import PipelineState

    request.validate()
    request.output.parent.mkdir(parents=True, exist_ok=True)
    started = time.monotonic()
    torch.cuda.reset_peak_memory_stats()
    checkpoint = request.checkpoint or request.output.with_suffix(request.output.suffix + ".latents.safetensors")
    cond_ckpt = checkpoint.with_name(checkpoint.name.removesuffix(".latents.safetensors") + ".conditioning.safetensors")
    num_frames = align_num_frames(request.duration)
    if checkpoint.exists() and not request.restart:
        _load_latent_checkpoint(checkpoint, expected_request=request)
        if not decode_output:
            return {"checkpoint": str(checkpoint), "frames": num_frames, "resumed": True}
        print(f"Resuming decode from {checkpoint}", flush=True)
        decoded = decode_checkpoint(checkpoint, request.output, request.model, progress)
        decoded.update({"frames": num_frames, "resumed": True, "elapsed_seconds": time.monotonic() - started})
        return decoded

    kwargs: dict[str, Any] = {
        "prompt": request.prompt, "height": request.height, "width": request.width,
        "num_frames": num_frames, "num_inference_steps": request.steps,
        "generator": torch.Generator(device="cpu").manual_seed(request.seed),
    }
    if request.workflow == "fl2va":
        if request.image:
            kwargs["image"] = load_image(request.image)
        if request.last_image:
            kwargs["last_image"] = load_image(request.last_image)
    elif request.workflow == "ref2va":
        kwargs["references"] = _build_references(request.references)

    cache_dir = env.minimax_h3_cache_directory()
    if request.workflow == "fl2va" and request.memory in {"auto", "hybrid"}:
        memory = "hybrid-split"
        if cond_ckpt.exists() and not request.restart:
            if progress:
                progress("Loading cached keyframe conditioning…", "conditioning")
            conditioned = _load_conditioning_checkpoint(cond_ckpt, request)
        else:
            if progress:
                progress("Encoding prompt and keyframes…", "conditioning")
            _write_status(checkpoint, "conditioning", output=str(request.output))
            cpipe, cmanager = _open_pipeline(request.model, "fl2va", cache_dir, managed=True)
            _replace_blocks(cpipe, ("before_encode", "text_encoder", "vae_encoder"))
            _load_expected_components(cpipe)
            cpipe.vae.decoder.to_empty(device="cpu")
            cpipe.vae.post_quant_conv.to_empty(device="cpu")
            _setup_text_encoder_disk_offload(cpipe.text_encoder, include_visual=True)
            cmanager.enable_auto_cpu_offload(device="cuda", offload_strategy=_OffloadEveryResidentComponent())
            vals = cpipe(**kwargs, output=["prompt_embeds", "text_token_tags", "condition_latents", "height", "width", "num_frames", "keyframe_anchors"])
            conditioned: ConditioningState = {
                "prompt_embeds": vals["prompt_embeds"], "text_token_tags": vals["text_token_tags"],
                "condition_latents": list(vals["condition_latents"]), "height": int(vals["height"]),
                "width": int(vals["width"]), "num_frames": num_frames, "keyframe_anchors": tuple(vals["keyframe_anchors"]),
            }
            _save_conditioning_checkpoint(cond_ckpt, request, conditioned)
            _release_pipeline(cpipe)
        _write_status(checkpoint, "denoising", conditioning_checkpoint=str(cond_ckpt))
        if progress:
            progress("Loading MiniMax H3 denoiser…", "loading")
        pipe, manager = _open_pipeline(request.model, "fl2va", cache_dir, managed=True)
        _replace_blocks(pipe, ("denoise",))
        _load_expected_components(pipe)
        _apply_lora(pipe.transformer, request)
        manager.enable_auto_cpu_offload(device="cuda", offload_strategy=_OffloadEveryResidentComponent())
        _make_transformer_offload_destructive(manager, pipe.transformer)
        backend = _configure_attention(pipe, request.attention)
        if progress:
            progress("Generating audio-video latents…", "generating")
        state = PipelineState()
        for k, v in conditioned.items():
            state.set(k, v)
        state.set("image", True)
        state.set("generator", torch.Generator(device="cpu").manual_seed(request.seed))
        state.set("num_inference_steps", request.steps)
        res = pipe(state=state, output=["latents", "audio_latents"])
    else:
        if progress:
            progress("Loading MiniMax H3 pipeline…", "loading")
        _write_status(checkpoint, "generating", output=str(request.output))
        pipe, backend, memory = build_pipeline(request)
        if progress:
            progress("Generating audio-video latents…", "generating")
        decode_blocks = _pop_decode_blocks(pipe._blocks)
        try:
            res = pipe(**kwargs, output=["latents", "audio_latents"])
        finally:
            for name, block in decode_blocks:
                pipe._blocks.sub_blocks[name] = block

    _save_latent_checkpoint(checkpoint, request, res["latents"], res["audio_latents"])
    meta: GenerationOutput = {
        "checkpoint": str(checkpoint), "frames": num_frames, "duration": Fraction(num_frames, 24),
        "attention": backend, "memory": memory, "resumed": False,
        "generation_elapsed_seconds": time.monotonic() - started,
        "generation_peak_gpu_memory_gib": torch.cuda.max_memory_allocated() / 2**30,
    }
    _release_generation_pipeline(pipe, request.workflow)
    if not decode_output:
        return meta
    return {**decode_checkpoint(checkpoint, request.output, request.model, progress), **meta, "elapsed_seconds": time.monotonic() - started}
