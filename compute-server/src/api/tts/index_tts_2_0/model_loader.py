from collections.abc import Callable
from dataclasses import dataclass
from functools import cache
from pathlib import Path
from typing import Literal, TypeVar

from huggingface_hub import hf_hub_download, snapshot_download
from safetensors.torch import load_file
import torch
from torch import Tensor, nn
from transformers import SeamlessM4TFeatureExtractor, Wav2Vec2BertModel

from api.model_progress import StreamedModelProgress
from .acoustic import AcousticModel
from .gpt import ConditioningConfig, UnifiedVoice
from .semantic_codec import EnhancedCodec, RepCodec
from .speaker_encoder import SpeakerEncoder
from .text import LANGUAGES, MultilingualTextTokenizer, TextTokenizer
from .vocoder import Vocoder, VocoderConfig

type IndexVersion = Literal["2.0", "2.5"]
_EMOTION_PROTOTYPE_COUNTS = (3, 17, 2, 8, 4, 5, 10, 24)
_M = TypeVar("_M", bound=nn.Module)


@dataclass(frozen=True, slots=True)
class ModelPaths:
    version: IndexVersion
    main: Path
    w2v_bert: Path
    semantic_codec: Path | None
    speaker_encoder: Path
    vocoder: Path


@dataclass(frozen=True, slots=True, eq=False)
class IndexModels:
    version: IndexVersion
    device: torch.device
    dtype: torch.dtype
    gpt_dtype: torch.dtype
    feature_extractor: SeamlessM4TFeatureExtractor
    semantic_model: Wav2Vec2BertModel
    semantic_mean: Tensor
    semantic_standard_deviation: Tensor
    semantic_codec: RepCodec | EnhancedCodec
    gpt: UnifiedVoice
    acoustic: AcousticModel
    speaker_encoder: SpeakerEncoder
    vocoder: Vocoder
    emotion_prototypes: tuple[Tensor, ...]
    speaker_prototypes: tuple[Tensor, ...]
    tokenizer: TextTokenizer | MultilingualTextTokenizer
    emotion_text_model: Path


def _load_meta(
    factory: Callable[[], _M], state: dict[str, Tensor], device: torch.device, dtype: torch.dtype,
    *, default_dtype: torch.dtype | None = None,
) -> _M:
    prev = torch.get_default_dtype()
    if default_dtype is not None:
        torch.set_default_dtype(default_dtype)
    try:
        with torch.device("meta"):
            module = factory()
    finally:
        if default_dtype is not None:
            torch.set_default_dtype(prev)
    module.to_empty(device=device)
    module.load_state_dict(state, strict=True)
    return module.to(device=device, dtype=dtype).eval()


@cache
def download_model_paths(cache_directory: Path, version: IndexVersion = "2.0") -> ModelPaths:
    cache_directory.mkdir(parents=True, exist_ok=True)
    c = str(cache_directory)
    shared = ["gpt.pth", "s2mel.pth", "wav2vec2bert_stats.pt", "feat1.pt", "feat2.pt", "qwen0.6bemo4-merge/*"]
    if version == "2.0":
        main = Path(snapshot_download("IndexTeam/IndexTTS-2", cache_dir=c, allow_patterns=["bpe.model", *shared]))
        semantic_codec: Path | None = Path(hf_hub_download("amphion/MaskGCT", "semantic_codec/model.safetensors", cache_dir=c, tqdm_class=StreamedModelProgress))
    else:
        main = Path(snapshot_download("IndexTeam/IndexTTS-2.5", cache_dir=c, allow_patterns=["codec.pth", "multilingual_zh_ja_yue_char_del.tiktoken", *shared]))
        semantic_codec = None
    return ModelPaths(
        version, main,
        Path(snapshot_download("facebook/w2v-bert-2.0", cache_dir=c, allow_patterns=["config.json", "model.safetensors", "preprocessor_config.json"])),
        semantic_codec,
        Path(hf_hub_download("funasr/campplus", "campplus_cn_common.bin", cache_dir=c, tqdm_class=StreamedModelProgress)),
        Path(snapshot_download("nvidia/bigvgan_v2_22khz_80band_256x", cache_dir=c, allow_patterns=["config.json", "bigvgan_generator.pt"])),
    )


def _tensor_map(values: object, path: Path) -> dict[str, Tensor]:
    if not isinstance(values, dict):
        raise ValueError(f"Checkpoint {path} must contain a state dictionary")
    result: dict[str, Tensor] = {}
    for k, v in values.items():
        if not isinstance(k, str) or not isinstance(v, Tensor):
            raise ValueError(f"Checkpoint {path} state dictionaries must map strings to tensors")
        result[k.removeprefix("module.")] = v
    return result


def _load_state(path: Path, key: str | None = None, *, fallback: bool = False) -> dict[str, Tensor]:
    loaded = torch.load(path, map_location="cpu", weights_only=True, mmap=True)
    if not isinstance(loaded, dict):
        raise ValueError(f"Checkpoint {path} must contain a mapping")
    selected = loaded.get(key) if key is not None else loaded
    if selected is None and fallback:
        selected = loaded
    return _tensor_map(selected, path)


@cache
def load_models(paths: ModelPaths, device: torch.device, dtype: torch.dtype) -> IndexModels:
    is_v25 = paths.version == "2.5"
    rt_dtype = torch.float32 if is_v25 else dtype
    feature_extractor = SeamlessM4TFeatureExtractor.from_pretrained(paths.w2v_bert, local_files_only=True)
    semantic_model = Wav2Vec2BertModel.from_pretrained(paths.w2v_bert, local_files_only=True, dtype=rt_dtype, device_map=device).eval()
    stats = _load_state(paths.main / "wav2vec2bert_stats.pt")
    semantic_mean, semantic_std = stats["mean"].to(device=device, dtype=rt_dtype), torch.sqrt(stats["var"]).to(device=device, dtype=rt_dtype)

    if is_v25:
        semantic_codec: RepCodec | EnhancedCodec = _load_meta(EnhancedCodec, _load_state(paths.main / "codec.pth", "model"), device, rt_dtype)
    else:
        if paths.semantic_codec is None:
            raise ValueError("IndexTTS 2.0 requires a semantic codec checkpoint path")
        semantic_codec = _load_meta(RepCodec, load_file(paths.semantic_codec, device=str(device)), device, rt_dtype)

    gpt = _load_meta(
        lambda: UnifiedVoice(
            layers=24, model_dim=1_280, heads=20, max_text_tokens=600, max_mel_tokens=1_815,
            number_text_tokens=60_509 if is_v25 else 12_000, start_text_token=0, stop_text_token=1,
            number_mel_codes=8_194, start_mel_token=8_192, stop_mel_token=8_193,
            condition_module=None if is_v25 else ConditioningConfig(512, 2_048, 8, 6, "conv2d2", 2),
            emo_condition_module=ConditioningConfig(512, 1_024, 4, 4, "conv2d2", 2),
            num_languages=len(LANGUAGES) if is_v25 else None, cast_emo_input=is_v25,
            version_label="IndexTTS 2.5" if is_v25 else "IndexTTS 2",
        ),
        _load_state(paths.main / "gpt.pth", "model", fallback=True), device, dtype, default_dtype=dtype,
    )
    gpt.prepare_for_inference()

    s2mel_path = paths.main / "s2mel.pth"
    s2mel = torch.load(s2mel_path, map_location="cpu", weights_only=True, mmap=True)
    if not isinstance(s2mel, dict) or not isinstance(net := s2mel.get("net"), dict):
        raise ValueError(f"Checkpoint {s2mel_path} is missing state group net")
    acoustic_state = {f"models.{name}.{k}": v for name, sub in net.items() if name in ("cfm", "length_regulator", "gpt_layer") for k, v in _tensor_map(sub, s2mel_path).items()}
    acoustic = _load_meta(AcousticModel, acoustic_state, device, rt_dtype)
    acoustic.prepare()

    speaker_encoder = _load_meta(SpeakerEncoder, _load_state(paths.speaker_encoder), device, rt_dtype)
    voc_cfg = VocoderConfig.model_validate_json((paths.vocoder / "config.json").read_text(encoding="utf-8"))
    vocoder = _load_meta(lambda: Vocoder(voc_cfg), _load_state(paths.vocoder / "bigvgan_generator.pt", "generator"), device, rt_dtype)

    def _protos(name: str, target_dtype: torch.dtype) -> tuple[Tensor, ...]:
        loaded = torch.load(paths.main / name, map_location="cpu", weights_only=True, mmap=True)
        if not isinstance(loaded, Tensor):
            raise ValueError(f"Checkpoint {name} must contain a tensor")
        parts = tuple(loaded.to(device=device, dtype=target_dtype).split(_EMOTION_PROTOTYPE_COUNTS, dim=0))
        if len(parts) != 8:
            raise ValueError("Emotion prototype checkpoint has an invalid shape")
        return parts

    tokenizer: TextTokenizer | MultilingualTextTokenizer = (
        MultilingualTextTokenizer(paths.main / "multilingual_zh_ja_yue_char_del.tiktoken", paths.main.parent / "indextts-2.5-normalizer-cache")
        if is_v25 else TextTokenizer(paths.main / "bpe.model", paths.main.parent / "indextts-normalizer-cache")
    )
    return IndexModels(
        paths.version, device, rt_dtype, dtype, feature_extractor, semantic_model, semantic_mean, semantic_std,
        semantic_codec, gpt, acoustic, speaker_encoder, vocoder,
        _protos("feat2.pt", dtype), _protos("feat1.pt", rt_dtype), tokenizer, paths.main / "qwen0.6bemo4-merge",
    )
