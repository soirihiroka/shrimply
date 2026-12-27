from __future__ import annotations

from collections.abc import Callable, Generator
from contextlib import contextmanager
from dataclasses import dataclass
from datetime import UTC, datetime
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import shutil
import time
import types
from typing import Any

import env
import torch

from api import gpu
from api.media import atomic_path
from api.video_generation.protocol import WorkerState
from .config import MODEL_ID, ReferenceSpec, align_num_frames, validate_canvas, validate_references

_TRANSFORMER_SKIP = ["proj_in", "audio_proj_in", "context_embedder", "time_embedder", "time_proj", "token_refiner", "norm_out", "proj_out", "audio_proj_out"]
_TEXT_ENCODER_SKIP = ["model.visual", "model.language_model.embed_tokens", "model.language_model.norm", "lm_head"]
def _offload_all(hooks: Any, *_args: Any) -> list[Any]: return list(hooks)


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
        if self.workflow not in {"t2va", "fl2va", "ref2va"} or not self.prompt.strip() or self.steps < 2:
            raise ValueError("Invalid workflow, prompt, or step count")
        if self.memory not in {"auto", "bf16", "hybrid", "stream", "int8"} or not 0 <= self.lora_scale <= 4:
            raise ValueError("Invalid memory mode or LoRA scale")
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
    from diffusers.modular_pipelines.minimax_h3 import MiniMaxH3AudioReference, MiniMaxH3ImageReference, MiniMaxH3VideoReference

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


def _manifest_dict(r: GenerationRequest) -> dict[str, Any]:
    return {
        "workflow": r.workflow, "prompt": r.prompt, "duration": {"numerator": r.duration.numerator, "denominator": r.duration.denominator},
        "width": r.width, "height": r.height, "steps": r.steps, "seed": r.seed, "model": r.model,
        "lora": r.lora, "lora_weight_name": r.lora_weight_name, "lora_scale": r.lora_scale,
        "image": r.image, "last_image": r.last_image, "references": [{"kind": x.kind, "source": x.source} for x in r.references],
    }


def _manifest_signature(manifest: dict[str, Any]) -> str:
    return hashlib.sha256(json.dumps(manifest, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def _write_status(checkpoint: Path, stage: str, **fields: Any) -> None:
    payload = {"stage": stage, "updated_at": datetime.now(UTC).isoformat(), **{k: v for k, v in fields.items() if v is not None}}
    with atomic_path(checkpoint.with_suffix(checkpoint.suffix + ".status.json")) as tmp:
        tmp.write_text(json.dumps(payload, indent=2) + "\n")


def _save_safetensors(checkpoint: Path, request: GenerationRequest, stage: str, tensors: dict[str, torch.Tensor], extra: dict[str, str] | None = None) -> None:
    from safetensors.torch import save_file

    manifest = _manifest_dict(request)
    metadata = {"stage": stage, "manifest": json.dumps(manifest), "signature": _manifest_signature(manifest), **(extra or {})}
    with atomic_path(checkpoint) as tmp:
        save_file({k: v.detach().to("cpu").contiguous() for k, v in tensors.items()}, str(tmp), metadata=metadata)
    _write_status(checkpoint, stage, checkpoint_path=str(checkpoint))


def _load_safetensors(checkpoint: Path, expected_stage: str, expected_request: GenerationRequest | None = None) -> tuple[dict[str, torch.Tensor], dict[str, str], dict[str, Any]]:
    from safetensors import safe_open
    from safetensors.torch import load_file

    if not checkpoint.is_file():
        raise FileNotFoundError(f"{expected_stage} checkpoint not found: {checkpoint}")
    with safe_open(checkpoint, framework="pt", device="cpu") as handle:
        meta = handle.metadata() or {}
    if meta.get("stage") != expected_stage:
        raise ValueError(f"checkpoint is not a completed {expected_stage} state: {checkpoint}")
    manifest, sig = json.loads(meta.get("manifest", "{}")), meta.get("signature")
    if not isinstance(manifest, dict) or sig != _manifest_signature(manifest):
        raise ValueError(f"checkpoint metadata signature is invalid: {checkpoint}")
    if expected_request is not None and sig != _manifest_signature(_manifest_dict(expected_request)):
        raise ValueError(f"checkpoint belongs to different generation arguments: {checkpoint}; use --restart to replace it")
    return load_file(checkpoint, device="cpu"), meta, manifest


def _save_conditioning_checkpoint(checkpoint: Path, request: GenerationRequest, values: dict[str, Any]) -> None:
    cond = values["condition_latents"]
    tensors = {"prompt_embeds": values["prompt_embeds"], "text_token_tags": values["text_token_tags"], **{f"condition_latents.{i}": lat for i, lat in enumerate(cond)}}
    _save_safetensors(checkpoint, request, "conditioned", tensors, {
        "height": str(values["height"]), "width": str(values["width"]),
        "num_frames": str(values.get("num_frames") or align_num_frames(request.duration)),
        "keyframe_anchors": json.dumps(list(values["keyframe_anchors"])), "condition_count": str(len(cond)),
    })


def _load_conditioning_checkpoint(checkpoint: Path, request: GenerationRequest) -> dict[str, Any]:
    tensors, meta, _ = _load_safetensors(checkpoint, "conditioned", request)
    anchors = json.loads(meta["keyframe_anchors"])
    if not isinstance(anchors, list) or not all(isinstance(a, str) for a in anchors):
        raise ValueError("conditioning checkpoint has invalid keyframe anchors")
    return {
        "prompt_embeds": tensors["prompt_embeds"], "text_token_tags": tensors["text_token_tags"],
        "condition_latents": [tensors[f"condition_latents.{i}"] for i in range(int(meta["condition_count"]))],
        "height": int(meta["height"]), "width": int(meta["width"]),
        "num_frames": align_num_frames(request.duration) if meta.get("num_frames") in {None, "None"} else int(meta["num_frames"]),
        "keyframe_anchors": tuple(anchors),
    }


def _disk_cache_root(module: Any, subdir: str) -> Path:
    return env.minimax_h3_disk_offload_cache_root() / (getattr(module.config, "_commit_hash", None) or "current") / subdir


def _enable_disk_groups(module: torch.nn.Module, path: Path) -> None:
    from diffusers.hooks import apply_group_offloading

    marker = path / ".complete"
    if path.exists() and not marker.is_file():
        shutil.rmtree(path)
    path.mkdir(parents=True, exist_ok=True)
    apply_group_offloading(module, onload_device="cuda", offload_device="cpu", offload_type="block_level", num_blocks_per_group=1, use_stream=False, offload_to_disk_path=str(path))
    marker.write_text("MiniMax H3 disk group cache ready\n")


def _pop_decode_blocks(blocks: Any) -> list[tuple[str, Any]]:
    return [(n, blocks.sub_blocks.pop(n)) for n in [k for k in blocks.sub_blocks if k == "decode" or k.startswith("decode.")]]


@contextmanager
def _without_decode_blocks(pipe: Any, *, active: bool = True) -> Generator[None]:
    saved = _pop_decode_blocks(pipe._blocks) if active else []
    try:
        yield
    finally:
        for name, block in saved:
            pipe._blocks.sub_blocks[name] = block


def _pipeline_state(**items: Any) -> Any:
    from diffusers.modular_pipelines.modular_pipeline import PipelineState

    state = PipelineState()
    for k, v in items.items():
        state.set(k, v)
    return state


def _open_pipeline(model: str, workflow: str, cache_dir: str | None, *, managed: bool = False) -> tuple[Any, Any]:
    from diffusers import ModularPipeline
    from diffusers.modular_pipelines.components_manager import ComponentsManager

    manager = ComponentsManager() if managed else None
    kwargs: dict[str, Any] = {"workflow": workflow, "cache_dir": cache_dir, **({"components_manager": manager} if manager is not None else {})}
    if (pipe := ModularPipeline.from_pretrained(model, **kwargs)) is None:
        raise RuntimeError(f"Could not load MiniMax H3 pipeline {model}")
    return pipe, manager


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
    return comp


def _build_offloaded_pipeline(request: GenerationRequest, cache_dir: str | None, *, quantize: bool) -> Any:
    from diffusers import MiniMaxH3Transformer3DModel
    from diffusers.hooks import apply_group_offloading
    from transformers import Qwen3VLForConditionalGeneration

    pipe, _ = _open_pipeline(request.model, request.workflow, cache_dir)
    t_name = _transformer_name(request.workflow)
    if quantize:
        from diffusers import TorchAoConfig
        from torchao.quantization import Int8WeightOnlyConfig
        from transformers import TorchAoConfig as TfTorchAoConfig

        qroot = env.minimax_h3_quantized_cache_root()
        transformer = _load_or_quantize(MiniMaxH3Transformer3DModel, request.model, t_name, cache_dir, qroot / t_name, TorchAoConfig(Int8WeightOnlyConfig(version=2), modules_to_not_convert=_TRANSFORMER_SKIP))
        text_encoder = _load_or_quantize(Qwen3VLForConditionalGeneration, request.model, "text_encoder", cache_dir, qroot / "text_encoder", TfTorchAoConfig(Int8WeightOnlyConfig(version=2), modules_to_not_convert=_TEXT_ENCODER_SKIP))
    else:
        transformer: Any = MiniMaxH3Transformer3DModel.from_pretrained(request.model, subfolder=t_name, cache_dir=cache_dir, dtype=torch.bfloat16, low_cpu_mem_usage=True)
        text_encoder: Any = Qwen3VLForConditionalGeneration.from_pretrained(request.model, subfolder="text_encoder", cache_dir=cache_dir, dtype=torch.bfloat16, low_cpu_mem_usage=True)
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


@gpu.model_loader
def _prepare_managed_pipeline(
    request: GenerationRequest, cache_dir: str | None,
    *, blocks: tuple[str, ...] | None = None, pop_decode: bool = False,
    offload_text: bool = False, include_visual: bool = False,
    drop_vae_decoder: bool = False, load_lora: bool = False, destructive_transformer: bool = False,
) -> Any:
    from diffusers.modular_pipelines.modular_pipeline import SequentialPipelineBlocks

    pipe, manager = _open_pipeline(request.model, request.workflow, cache_dir, managed=True)
    with _without_decode_blocks(pipe, active=pop_decode):
        if blocks is not None:
            selected = {}
            for req in blocks:
                if req in pipe._blocks.sub_blocks:
                    selected[req] = pipe._blocks.sub_blocks[req]
                else:
                    selected.update({k.removeprefix(req + "."): b for k, b in pipe._blocks.sub_blocks.items() if k.startswith(req + ".")})
            if not selected:
                raise KeyError(f"none of the requested pipeline stages exist: {blocks}")
            pipe._blocks = SequentialPipelineBlocks.from_blocks_dict(selected)
        pipe.load_components(names=list(dict.fromkeys(s.name for s in pipe._blocks.expected_components if s.name is not None)), dtype=torch.bfloat16)
    transformer = getattr(pipe, _transformer_name(request.workflow), None)
    if load_lora and transformer is not None:
        _apply_lora(transformer, request)
    if drop_vae_decoder:
        pipe.vae.decoder.to_empty(device="cpu")
        pipe.vae.post_quant_conv.to_empty(device="cpu")
    if offload_text:
        root = _disk_cache_root(pipe.text_encoder, "text_encoder")
        print(f"Preparing disk-backed conditioner groups in {root}", flush=True)
        lm = pipe.text_encoder.model.language_model
        _enable_disk_groups(lm.embed_tokens, root / "embed_tokens")
        _enable_disk_groups(lm, root / "language_model")
        if include_visual:
            _enable_disk_groups(pipe.text_encoder.model.visual, root / "visual")
    manager.enable_auto_cpu_offload(device="cuda", offload_strategy=_offload_all)
    if destructive_transformer and transformer is not None:
        if (hook := next((h for h in manager.model_hooks or [] if h.model is transformer), None)) is None:
            raise RuntimeError("ComponentsManager did not attach an offload hook to the H3 transformer")
        hook.offload = types.MethodType(lambda self: self.model.to_empty(device="cpu"), hook)
    return pipe


def _release_generation_pipeline(pipe: Any, workflow: str | None = None) -> None:
    targets = [getattr(pipe, _transformer_name(workflow), None)] if workflow else list(getattr(pipe, "components", {}).values())
    for comp in targets:
        if isinstance(comp, torch.nn.Module):
            try:
                first = next(comp.parameters(), None)
                if workflow is None or (first is not None and first.device.type == "cuda"):
                    comp.to_empty(device="cpu")
            except (AttributeError, RuntimeError):
                pass
    del pipe
    gpu.clear_cuda_cache("cuda", collect=True)


@gpu.model_loader
def _build_decode_pipeline(model: str, workflow: str, cache_dir: str | None) -> Any:
    from diffusers.modular_pipelines.modular_pipeline import SequentialPipelineBlocks

    pipe, _ = _open_pipeline(model, workflow, cache_dir)
    if not (decode_blocks := _pop_decode_blocks(pipe._blocks)):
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
        root = _disk_cache_root(pipe.vae, "decode")
        print(f"Preparing disk-backed video decoder groups in {root}", flush=True)
        _enable_disk_groups(pipe.vae.decoder, root / "video_vae")
    pipe.audio_vae.to("cuda")
    return pipe


def decode_checkpoint(checkpoint: Path, output: Path, model: str = MODEL_ID, progress: Callable[[str, WorkerState], None] | None = None) -> dict[str, Any]:
    from api.media import encode_video

    started = time.monotonic()
    tensors, _, manifest = _load_safetensors(checkpoint, "denoised")
    _write_status(checkpoint, "decoding", output=str(output))
    if progress is not None:
        progress("Decoding and muxing audio-video…", "decoding")
    pipe = _build_decode_pipeline(model, manifest["workflow"], env.minimax_h3_cache_directory())
    results = pipe(state=_pipeline_state(latents=tensors["latents"].to("cuda"), audio_latents=tensors["audio_latents"].to("cuda"), output_type="np"), output=["videos", "audio", "sampling_rate"])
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
    return {"output": str(output), "checkpoint": str(checkpoint), "sampling_rate": rate, "decode_elapsed_seconds": elapsed, "peak_gpu_memory_gib": torch.cuda.max_memory_allocated() / 2**30}


@gpu.model_loader
def build_pipeline(request: GenerationRequest) -> tuple[Any, str, str]:
    cache_dir = env.minimax_h3_cache_directory()
    memory = ("hybrid" if torch.cuda.mem_get_info()[0] >= 70 * 2**30 else "stream") if request.memory == "auto" else request.memory
    if memory in {"int8", "stream"}:
        pipe = _build_offloaded_pipeline(request, cache_dir, quantize=(memory == "int8"))
    elif memory == "hybrid":
        pipe = _prepare_managed_pipeline(request, cache_dir, pop_decode=True, offload_text=True, include_visual=(request.workflow != "t2va"), drop_vae_decoder=(request.workflow != "t2va"), load_lora=True, destructive_transformer=True)
    else:
        pipe, manager = _open_pipeline(request.model, request.workflow, cache_dir, managed=True)
        pipe.load_components(dtype=torch.bfloat16)
        _apply_lora(getattr(pipe, _transformer_name(request.workflow)), request)
        manager.enable_auto_cpu_offload(device="cuda", memory_reserve_margin="12GB")
    return pipe, _configure_attention(pipe, request.attention), memory


def generate(request: GenerationRequest, progress: Callable[[str, WorkerState], None] | None = None, decode_output: bool = True) -> dict[str, Any]:
    from api.media import load_image

    emit = progress or (lambda _m, _s: None)
    request.validate()
    request.output.parent.mkdir(parents=True, exist_ok=True)
    started = time.monotonic()
    checkpoint = request.checkpoint or request.output.with_suffix(request.output.suffix + ".latents.safetensors")
    cond_ckpt = checkpoint.with_name(checkpoint.name.removesuffix(".latents.safetensors") + ".conditioning.safetensors")
    num_frames = align_num_frames(request.duration)
    if checkpoint.exists() and not request.restart:
        _load_safetensors(checkpoint, "denoised", expected_request=request)
        if not decode_output:
            return {"checkpoint": str(checkpoint), "frames": num_frames, "resumed": True}
        print(f"Resuming decode from {checkpoint}", flush=True)
        return {**decode_checkpoint(checkpoint, request.output, request.model, progress), "frames": num_frames, "resumed": True, "elapsed_seconds": time.monotonic() - started}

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
            emit("Loading cached keyframe conditioning…", "conditioning")
            conditioned = _load_conditioning_checkpoint(cond_ckpt, request)
        else:
            emit("Encoding prompt and keyframes…", "conditioning")
            _write_status(checkpoint, "conditioning", output=str(request.output))
            cpipe = _prepare_managed_pipeline(request, cache_dir, blocks=("before_encode", "text_encoder", "vae_encoder"), offload_text=True, include_visual=True, drop_vae_decoder=True)
            vals = cpipe(**kwargs, output=["prompt_embeds", "text_token_tags", "condition_latents", "height", "width", "num_frames", "keyframe_anchors"])
            conditioned = {
                "prompt_embeds": vals["prompt_embeds"], "text_token_tags": vals["text_token_tags"],
                "condition_latents": list(vals["condition_latents"]), "height": int(vals["height"]),
                "width": int(vals["width"]), "num_frames": num_frames, "keyframe_anchors": tuple(vals["keyframe_anchors"]),
            }
            _save_conditioning_checkpoint(cond_ckpt, request, conditioned)
            _release_generation_pipeline(cpipe)
        _write_status(checkpoint, "denoising", conditioning_checkpoint=str(cond_ckpt))
        emit("Loading MiniMax H3 denoiser…", "loading")
        pipe = _prepare_managed_pipeline(request, cache_dir, blocks=("denoise",), load_lora=True, destructive_transformer=True)
        backend = _configure_attention(pipe, request.attention)
        emit("Generating audio-video latents…", "generating")
        state = _pipeline_state(**conditioned, image=True, generator=torch.Generator(device="cpu").manual_seed(request.seed), num_inference_steps=request.steps)
        res = pipe(state=state, output=["latents", "audio_latents"])
    else:
        emit("Loading MiniMax H3 pipeline…", "loading")
        _write_status(checkpoint, "generating", output=str(request.output))
        pipe, backend, memory = build_pipeline(request)
        emit("Generating audio-video latents…", "generating")
        with _without_decode_blocks(pipe):
            res = pipe(**kwargs, output=["latents", "audio_latents"])

    _save_safetensors(checkpoint, request, "denoised", {"latents": res["latents"], "audio_latents": res["audio_latents"]})
    meta: dict[str, Any] = {
        "checkpoint": str(checkpoint), "frames": num_frames, "duration": Fraction(num_frames, 24),
        "attention": backend, "memory": memory, "resumed": False,
        "generation_elapsed_seconds": time.monotonic() - started,
        "generation_peak_gpu_memory_gib": torch.cuda.max_memory_allocated() / 2**30,
    }
    _release_generation_pipeline(pipe, request.workflow)
    return meta if not decode_output else {**decode_checkpoint(checkpoint, request.output, request.model, progress), **meta, "elapsed_seconds": time.monotonic() - started}
