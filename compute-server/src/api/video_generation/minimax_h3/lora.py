from __future__ import annotations

import hashlib
from pathlib import Path
import re
from typing import TYPE_CHECKING, Any

import env

from api.media import atomic_path

if TYPE_CHECKING:
    from diffusers import MiniMaxH3Transformer3DModel

DEFAULT_LORA_WEIGHT_NAME = "minimax_h3_looping_sketch_anime_v1.safetensors"
SKETCH_LORA_ID = "Inner-Reflections/MiniMax-H3-Looping-Sketch-Anime"
SKETCH_LORA_REVISION = "9c88fbc800ea87d745137f1b637c08aa1a5e3bd6"
CONVERSION_VERSION = "2"
MUSUBI_KEY = re.compile(r"^lora_unet_blocks_(?P<block>\d+)_(?P<module>attn_qkv_proj|attn_out_proj|mlp_fc1|mlp_fc2)\.(?P<part>alpha|lora_down\.weight|lora_up\.weight)$")
DIRECT_TARGETS = {"attn_out_proj": "attn.to_out.0", "mlp_fc1": "ff.net.0.proj", "mlp_fc2": "ff.net.2"}
_EXPECTED_GROUPS = {(b, m) for b in range(50) for m in (*DIRECT_TARGETS, "attn_qkv_proj")}
_EXPECTED_PARTS = frozenset(("alpha", "lora_down.weight", "lora_up.weight"))


def resolve_lora(source: str, weight_name: str | None = None) -> tuple[Path, str]:
    local = Path(source).expanduser()
    if local.is_file():
        return local.resolve(), "local"
    if local.exists():
        raise ValueError(f"LoRA source is not a file: {local}")
    from huggingface_hub import HfApi, hf_hub_download

    if (revision := SKETCH_LORA_REVISION if source == SKETCH_LORA_ID else HfApi().model_info(source).sha) is None:
        raise ValueError(f"LoRA repository {source!r} has no immutable revision")
    return Path(hf_hub_download(source, filename=weight_name or DEFAULT_LORA_WEIGHT_NAME, revision=revision)), revision


def _source_groups(handle: Any) -> dict[tuple[int, str], dict[str, str]]:
    groups: dict[tuple[int, str], dict[str, str]] = {}
    for key in handle.keys():
        if (m := MUSUBI_KEY.fullmatch(key)) is None:
            raise ValueError(f"unsupported MiniMax H3 LoRA tensor: {key}")
        groups.setdefault((int(m["block"]), m["module"]), {})[m["part"]] = key
    if set(groups) != _EXPECTED_GROUPS or any(set(parts) != _EXPECTED_PARTS for parts in groups.values()):
        raise ValueError("LoRA does not cover the expected 50 complete H3 tensor groups")
    return groups


def convert_musubi_lora(source: Path, output: Path) -> Path:
    import torch
    from safetensors import safe_open
    from safetensors.torch import save_file

    converted: dict[str, torch.Tensor] = {}
    meta = {
        "format": "pt", "source_format": "musubi-minimax-h3", "source_file": source.name,
        "conversion": "split fused qkv up projection; fold alpha/rank into lora_B", "conversion_version": CONVERSION_VERSION,
    }
    with safe_open(source, framework="pt", device="cpu") as handle:
        src_meta = handle.metadata() or {}
        if (arch := src_meta.get("modelspec.architecture")) not in {None, "MiniMax-H3/lora"}:
            raise ValueError(f"expected a MiniMax-H3 LoRA, found architecture {arch!r}")
        if mode := src_meta.get("ss_h3_training_mode"):
            meta["training_mode"] = mode
        for (block, module), parts in sorted(_source_groups(handle).items()):
            down, up = handle.get_tensor(parts["lora_down.weight"]), handle.get_tensor(parts["lora_up.weight"])
            if down.ndim != 2 or up.ndim != 2 or down.shape[0] != up.shape[1]:
                raise ValueError(f"invalid LoRA shapes for block {block} {module}: {down.shape}, {up.shape}")
            scaled_up = up * (float(handle.get_tensor(parts["alpha"]).item()) / down.shape[0])
            prefix = f"transformer.transformer_blocks.{block}."
            if module == "attn_qkv_proj":
                if up.shape[0] % 3:
                    raise ValueError(f"QKV up projection cannot split into thirds: {up.shape}")
                for target, chunk in zip(("attn.to_q", "attn.to_k", "attn.to_v"), scaled_up.chunk(3, dim=0), strict=True):
                    converted[f"{prefix}{target}.lora_A.weight"] = down.clone()
                    converted[f"{prefix}{target}.lora_B.weight"] = chunk.contiguous()
            else:
                target = DIRECT_TARGETS[module]
                converted[f"{prefix}{target}.lora_A.weight"], converted[f"{prefix}{target}.lora_B.weight"] = down, scaled_up
    with atomic_path(output) as tmp:
        save_file(converted, str(tmp), metadata=meta)
    return output


def prepare_lora(source: str, weight_name: str | None = None) -> Path:
    resolved, revision = resolve_lora(source, weight_name)
    st = resolved.stat()
    digest = hashlib.sha256(f"{resolved.resolve()}:{st.st_size}:{st.st_mtime_ns}:{revision}:{CONVERSION_VERSION}".encode()).hexdigest()[:16]
    output = env.minimax_h3_lora_cache_root() / f"{resolved.stem}-{digest}.diffusers.safetensors"
    if not output.is_file():
        print(f"Converting Musubi MiniMax H3 LoRA to {output}", flush=True)
        convert_musubi_lora(resolved, output)
    return output


def load_lora(transformer: MiniMaxH3Transformer3DModel, source: str, scale: float, weight_name: str | None = None, workflow: str | None = None) -> Path:
    if not 0 <= scale <= 4:
        raise ValueError("LoRA scale must be between 0 and 4")
    load_adapter, set_adapters = getattr(transformer, "load_lora_adapter", None), getattr(transformer, "set_adapters", None)
    if not callable(load_adapter) or not callable(set_adapters):
        raise TypeError("MiniMax H3 transformer does not support LoRA adapters")
    converted = prepare_lora(source, weight_name)
    from safetensors import safe_open

    with safe_open(converted, framework="pt", device="cpu") as handle:
        training_mode = (handle.metadata() or {}).get("training_mode")
    if workflow == "ref2va" and training_mode and not training_mode.startswith("ref2va"):
        raise ValueError(f"LoRA was trained for {training_mode}, which uses H3's transformer partition; it cannot be applied to transformer_ref for ref2va")
    load_adapter(converted, prefix="transformer", adapter_name="minimax_h3_user", low_cpu_mem_usage=True)
    set_adapters("minimax_h3_user", weights=scale)
    return converted
