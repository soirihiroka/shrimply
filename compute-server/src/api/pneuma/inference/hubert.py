import logging
import sys
import types
from functools import lru_cache
from pathlib import Path
from typing import Literal

import torch
import torch.nn as nn
from huggingface_hub import hf_hub_download
from safetensors.torch import load_model, save_file

from api.pneuma.inference.runtime import (
    LEGACY_RVC_REPO_ID,
    ModelVersion,
    get_device,
    hubert_output_layer,
    model_cache_dir,
    resolve_safetensors_asset,
    to_half_or_float,
    use_half_precision,
)


def _disable_transformers_torchvision() -> None:
    import transformers.utils as tu
    import transformers.utils.import_utils as iu

    for fn in (iu.is_torchvision_available, iu.is_torchvision_v2_available):
        if callable(clear := getattr(fn, "cache_clear", None)):
            clear()
    for mod in (iu, tu):
        setattr(mod, "is_torchvision_available", lambda: False)
        setattr(mod, "is_torchvision_v2_available", lambda: False)


_disable_transformers_torchvision()

from transformers import HubertConfig, HubertForCTC, HubertModel

logger = logging.getLogger("shrimply.pneuma")
HUBERT_MODEL_DIR = model_cache_dir("hubert")
HUBERT_LARGE_MODEL_ID = "facebook/hubert-large-ls960-ft"
HUBERT_ALLOWED_UNEXPECTED_KEYS = frozenset(
    ("encoder.layer_norm.bias", "encoder.layer_norm.weight")
)
_FAIRSEQ_MAP = {
    "post_extract_proj": "feature_projection.projection",
    "encoder.pos_conv.0": "encoder.pos_conv_embed.conv",
    "self_attn.k_proj": "encoder.layers.*.attention.k_proj",
    "self_attn.v_proj": "encoder.layers.*.attention.v_proj",
    "self_attn.q_proj": "encoder.layers.*.attention.q_proj",
    "self_attn.out_proj": "encoder.layers.*.attention.out_proj",
    "self_attn_layer_norm": "encoder.layers.*.layer_norm",
    "fc1": "encoder.layers.*.feed_forward.intermediate_dense",
    "fc2": "encoder.layers.*.feed_forward.output_dense",
    "final_layer_norm": "encoder.layers.*.final_layer_norm",
    "encoder.layer_norm": "encoder.layer_norm",
    "layer_norm": "feature_projection.layer_norm",
    "w2v_model.layer_norm": "feature_projection.layer_norm",
    "mask_emb": "masked_spec_embed",
}


class HubertModelWrapper(nn.Module):
    def __init__(
        self, hf_model: HubertModel, feature_dim: Literal[768, 1024], default_output_layer: int
    ) -> None:
        super().__init__()
        self.model = hf_model
        self.feature_dim = feature_dim
        self.default_output_layer = default_output_layer

    def extract_features(
        self,
        source: torch.Tensor,
        padding_mask: torch.Tensor | None = None,
        output_layer: int = 12,
    ) -> tuple[torch.Tensor, torch.Tensor | None]:
        n_layers = self.model.config.num_hidden_layers
        if not 0 <= output_layer <= n_layers:
            raise ValueError(f"Requested HuBERT output_layer={output_layer} outside 0..{n_layers}.")
        outputs = self.model(
            input_values=source,
            attention_mask=~padding_mask if padding_mask is not None else None,
            output_hidden_states=True,
            return_dict=True,
        )
        feats = outputs.hidden_states[output_layer]
        if feats.shape[-1] != self.feature_dim:
            raise ValueError(f"Expected HuBERT feature dim {self.feature_dim}, got {feats.shape[-1]}.")
        return feats, padding_mask


def convert_fairseq_to_hf(model_path: Path, safetensors_path: Path) -> None:
    if "fairseq" not in sys.modules:
        for name in ("fairseq", "fairseq.data", "fairseq.data.dictionary"):
            sys.modules[name] = types.ModuleType(name)
        setattr(sys.modules["fairseq.data.dictionary"], "Dictionary", type("DummyDict", (), {}))

    fairseq_dict = torch.load(model_path, weights_only=False)["model"]
    hf_dict = HubertModel(HubertConfig()).state_dict()
    mapped_dict: dict[str, torch.Tensor] = {}

    for name, value in fairseq_dict.items():
        if "conv_layers" in name:
            parts = name.split(".")
            layer_idx, type_idx, weight_type = int(parts[2]), int(parts[3]), parts[4]
            if type_idx == 0:
                mapped_dict[f"feature_extractor.conv_layers.{layer_idx}.conv.{weight_type}"] = value
            elif type_idx == 2:
                mapped_dict[f"feature_extractor.conv_layers.{layer_idx}.layer_norm.{weight_type}"] = value
            continue
        for src, dst in _FAIRSEQ_MAP.items():
            if src in name:
                if "*" in dst:
                    dst = dst.replace("*", name.split(src)[0].split(".")[-2])
                wtype = name.split(".")[-1]
                suffix = {
                    "weight_g": ".parametrizations.weight.original0",
                    "weight_v": ".parametrizations.weight.original1",
                    "weight": ".weight",
                    "bias": ".bias",
                }.get(wtype, "")
                mapped_dict[f"{dst}{suffix}"] = value
                break

    for k, v in mapped_dict.items():
        if k in hf_dict and hf_dict[k].shape == v.shape:
            hf_dict[k] = v
    save_file(hf_dict, safetensors_path)
    model_path.unlink(missing_ok=True)


def _finalize_hubert(
    hf_model: HubertModel, feature_dim: Literal[768, 1024], output_layer: int, label: str
) -> HubertModelWrapper:
    hf_model = to_half_or_float(hf_model, use_half_precision(), label)
    return HubertModelWrapper(hf_model, feature_dim, output_layer).to(get_device()).eval()


@lru_cache(maxsize=1)
def get_hubert() -> HubertModelWrapper:
    safetensors_path = resolve_safetensors_asset(
        safetensors_path=HUBERT_MODEL_DIR / "hubert_base.safetensors",
        convert_legacy=convert_fairseq_to_hf,
        asset_name="HuBERT base",
        download_legacy=lambda d: Path(
            hf_hub_download(repo_id=LEGACY_RVC_REPO_ID, filename="hubert_base.pt", local_dir=d)
        ),
    )
    hf_model = HubertModel(HubertConfig())
    load_model(hf_model, safetensors_path, device=str(get_device()))
    return _finalize_hubert(hf_model, 768, 12, "HuBERT")


@lru_cache(maxsize=2)
def get_hubert_large(output_layer: int = 12) -> HubertModelWrapper:
    safetensors_path = HUBERT_MODEL_DIR / f"hubert_large_layer{output_layer}.safetensors"
    if not safetensors_path.exists():
        logger.info("Downloading HuBERT large from %s to extract layers 0-%s", HUBERT_LARGE_MODEL_ID, output_layer - 1)
        safetensors_path.parent.mkdir(parents=True, exist_ok=True)
        full_model = HubertForCTC.from_pretrained(HUBERT_LARGE_MODEL_ID).hubert
        pruned = {
            name: val.detach().cpu().contiguous()
            for name, val in full_model.state_dict().items()
            if not name.startswith("encoder.layer_norm.")
            and (
                not name.startswith("encoder.layers.")
                or int(name.removeprefix("encoder.layers.").split(".", 1)[0]) < output_layer
            )
        }
        save_file(pruned, safetensors_path)
    cfg = HubertConfig(
        conv_bias=True,
        do_stable_layer_norm=True,
        feat_extract_norm="layer",
        feat_proj_dropout=0.1,
        hidden_size=1024,
        intermediate_size=4096,
        num_attention_heads=16,
        num_hidden_layers=output_layer,
    )
    hf_model = HubertModel(cfg)
    hf_model.encoder.add_module("layer_norm", nn.Identity())
    missing, unexpected = load_model(hf_model, safetensors_path, strict=False)
    if missing or set(unexpected) - HUBERT_ALLOWED_UNEXPECTED_KEYS:
        raise RuntimeError(f"Could not load pruned HuBERT large: missing={missing}, unexpected={unexpected}")
    return _finalize_hubert(hf_model, 1024, output_layer, "HuBERT large")


def content_model_for_version(version: ModelVersion) -> HubertModelWrapper:
    if version in {"v3", "v3.2", "v3.3"}:
        return get_hubert_large(output_layer=hubert_output_layer(version))
    return get_hubert()
