from collections.abc import Callable
from importlib import import_module
from importlib.machinery import ModuleSpec
import sys
from types import ModuleType
from typing import Any

import torch
from transformers.cache_utils import Cache
from transformers.configuration_utils import ALLOWED_LAYER_TYPES, PreTrainedConfig
from transformers.masking_utils import create_causal_mask, create_sliding_window_causal_mask
from transformers.modeling_rope_utils import RotaryEmbeddingConfigMixin
from transformers.models.mimi.modeling_mimi import MimiTransformerModel
import transformers.utils as transformers_utils
import transformers.utils.generic as transformers_generic
from transformers.utils.generic import merge_with_config_defaults

for _dep in ("onnxruntime", "sox"):
    _mod = ModuleType(_dep)
    _mod.__spec__ = ModuleSpec(_dep, loader=None)
    sys.modules[_dep] = _mod

_orig_check, _orig_doc = transformers_generic.check_model_inputs, transformers_utils.auto_docstring
transformers_generic.check_model_inputs = lambda func=None: merge_with_config_defaults if func is None else merge_with_config_defaults(func)
transformers_utils.auto_docstring = lambda obj=None, **_kw: obj if obj is not None else (lambda doc: doc)
try:
    qwen_tts = import_module("qwen_tts")
finally:
    transformers_generic.check_model_inputs, transformers_utils.auto_docstring = _orig_check, _orig_doc

Qwen3TTSModel, VoiceClonePromptItem = qwen_tts.Qwen3TTSModel, qwen_tts.VoiceClonePromptItem
_cfg_mod = import_module("qwen_tts.core.models.configuration_qwen3_tts")
_model_mod = import_module("qwen_tts.core.models.modeling_qwen3_tts")
_tok_mod = import_module("qwen_tts.core.tokenizer_12hz.modeling_qwen3_tts_tokenizer_v2")
_tok_cls = import_module("qwen_tts.inference.qwen3_tts_tokenizer").Qwen3TTSTokenizer
_rotary_types = (
    _model_mod.Qwen3TTSRotaryEmbedding,
    _model_mod.Qwen3TTSTalkerRotaryEmbedding,
    _tok_mod.Qwen3TTSTokenizerV2DecoderRotatoryEmbedding,
)


def _validate_rope(config: RotaryEmbeddingConfigMixin, ignore_keys: set[str] | None = None) -> None:
    del ignore_keys
    config.standardize_rope_params()
    if not isinstance(config, PreTrainedConfig):
        raise TypeError("Qwen rope configuration is not a Transformers config")
    config.validate_rope()


def _validate_layer_types(layer_types: list[str], num_hidden_layers: int | None = None, attention: bool = True) -> None:
    del attention
    if not all(layer in ALLOWED_LAYER_TYPES for layer in layer_types):
        raise ValueError(f"The layer type entries must be in {ALLOWED_LAYER_TYPES}")
    if num_hidden_layers is not None and num_hidden_layers != len(layer_types):
        raise ValueError(f"num_hidden_layers ({num_hidden_layers}) must equal len(layer_types) ({len(layer_types)})")


def _default_rope(config: Any, device: torch.device | None = None, seq_len: int | None = None, layer_type: str | None = None) -> tuple[torch.Tensor, float]:
    del seq_len, layer_type
    configured = getattr(config, "head_dim", None)
    head_dim = configured if isinstance(configured, int) else config.hidden_size // config.num_attention_heads
    freqs = torch.arange(0, head_dim, 2, dtype=torch.int64, device=device).float()
    return 1.0 / (config.rope_theta ** (freqs / head_dim)), 1.0


def _window_mask(batch: int, positions: torch.Tensor, key_count: int, window: int | None = None) -> torch.Tensor:
    keys = torch.arange(key_count, device=positions.device)
    mask = keys <= positions[:, None]
    if window is not None:
        mask = mask & (keys > positions[:, None] - window)
    return mask[None, None].expand(batch, -1, -1, -1)


def _mimi_encoder_mask(module: MimiTransformerModel, inputs: tuple[torch.Tensor, ...], kwargs: dict[str, Any]) -> tuple[tuple[torch.Tensor, ...], dict[str, Any]]:
    if not inputs:
        raise RuntimeError("Qwen Mimi encoder received no hidden states")
    hidden = inputs[0]
    past = kwargs.get("past_key_values")
    past_len = past.get_seq_length() if isinstance(past, Cache) else 0
    total = past_len + hidden.shape[1]
    kwargs["attention_mask"] = _window_mask(hidden.shape[0], torch.arange(past_len, total, device=hidden.device), total, module.config.sliding_window)
    return inputs, kwargs


def prepare_qwen_model(model: Qwen3TTSModel) -> None:
    speech_tokenizer = model.model.speech_tokenizer
    if not isinstance(speech_tokenizer, _tok_cls):
        raise TypeError("Qwen model has an invalid speech tokenizer")
    roots = (model.model, speech_tokenizer.model)
    if not all(isinstance(r, torch.nn.Module) for r in roots):
        raise TypeError("Qwen model has invalid module roots")
    for root in roots:
        for module in root.modules():
            if isinstance(module, MimiTransformerModel):
                module.register_forward_pre_hook(_mimi_encoder_mask, with_kwargs=True)
            elif isinstance(module, _rotary_types):
                inv_freq = module.inv_freq
                if not isinstance(inv_freq, torch.Tensor):
                    raise TypeError("Qwen rotary embedding has invalid frequencies")
                freqs, module.attention_scaling = _default_rope(module.config, inv_freq.device)
                inv_freq.copy_(freqs)
                module.original_inv_freq = inv_freq


_orig_repeat_kv = _model_mod.repeat_kv


def _repeat_kv(hidden_states: torch.Tensor, n_rep: int) -> torch.Tensor:
    return torch.repeat_interleave(hidden_states, n_rep, dim=1) if hidden_states.dtype == torch.bfloat16 and n_rep != 1 else _orig_repeat_kv(hidden_states, n_rep)


def _mask_wrapper(base_fn: Callable[..., Any], *, tokenizer: bool = False, sliding: bool = False) -> Callable[..., Any]:
    def mask_fn(config: Any, input_embeds: torch.Tensor, attention_mask: torch.Tensor | None, cache_position: torch.Tensor | None, past_key_values: Cache | None, position_ids: torch.Tensor | None = None) -> Any:
        if not tokenizer or attention_mask is not None:
            return base_fn(config, input_embeds, attention_mask, past_key_values, position_ids)
        positions = cache_position if cache_position is not None else torch.arange(input_embeds.shape[1], device=input_embeds.device)
        key_count = input_embeds.shape[1] + (past_key_values.get_seq_length() if past_key_values is not None else 0)
        return _window_mask(input_embeds.shape[0], positions, key_count, config.sliding_window if sliding else None)

    return mask_fn


_talker_cls, _talker_out = _model_mod.Qwen3TTSTalkerForConditionalGeneration, _model_mod.Qwen3TTSTalkerOutputWithPast
_orig_talker_forward = _talker_cls.forward


def _talker_forward(self: Any, *args: Any, **kwargs: Any) -> Any:
    seq = kwargs.get("inputs_embeds")
    if seq is None:
        seq = kwargs.get("input_ids") if "input_ids" in kwargs else (args[0] if args else None)
    if kwargs.get("cache_position") is None and isinstance(seq, torch.Tensor):
        past = kwargs.get("past_key_values")
        past_len = past.get_seq_length() if isinstance(past, Cache) else 0
        kwargs["cache_position"] = torch.arange(past_len, past_len + seq.shape[1], device=seq.device)
    output = _orig_talker_forward(self, *args, **kwargs)
    if not isinstance(output, _talker_out):
        raise TypeError("Qwen talker returned an invalid model output")
    return output


setattr(_cfg_mod, "rope_config_validation", _validate_rope)
setattr(_cfg_mod, "layer_type_validation", _validate_layer_types)
_cfg_mod.Qwen3TTSTalkerConfig.pad_token_id = None
_cfg_mod.Qwen3TTSTalkerCodePredictorConfig.pad_token_id = None
setattr(_talker_cls, "forward", _talker_forward)
for _target, _is_tok in ((_model_mod, False), (_tok_mod, True)):
    setattr(_target, "repeat_kv", _repeat_kv)
    setattr(_target, "ROPE_INIT_FUNCTIONS", {**getattr(_target, "ROPE_INIT_FUNCTIONS"), "default": _default_rope})
    setattr(_target, "create_causal_mask", _mask_wrapper(create_causal_mask, tokenizer=_is_tok))
    setattr(_target, "create_sliding_window_causal_mask", _mask_wrapper(create_sliding_window_causal_mask, tokenizer=_is_tok, sliding=True))
