from collections.abc import Callable
from dataclasses import dataclass
from functools import cache
from pathlib import Path
from typing import Literal, TypeVar

from huggingface_hub import hf_hub_download, snapshot_download
from pydantic import BaseModel, ConfigDict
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


class VocoderFileConfig(BaseModel):
    model_config = ConfigDict(extra="ignore", strict=True)

    resblock: Literal["1"]
    num_mels: int
    upsample_initial_channel: int
    upsample_rates: list[int]
    upsample_kernel_sizes: list[int]
    resblock_kernel_sizes: list[int]
    resblock_dilation_sizes: list[list[int]]
    activation: Literal["snakebeta"]
    snake_logscale: bool
    use_bias_at_final: bool
    use_tanh_at_final: bool

    def runtime_config(self) -> VocoderConfig:
        return VocoderConfig(
            mel_channels=self.num_mels,
            initial_channels=self.upsample_initial_channel,
            upsample_rates=tuple(self.upsample_rates),
            upsample_kernel_sizes=tuple(self.upsample_kernel_sizes),
            residual_kernel_sizes=tuple(self.resblock_kernel_sizes),
            residual_dilations=tuple(tuple(v) for v in self.resblock_dilation_sizes),
            snake_logscale=self.snake_logscale,
            use_final_tanh=self.use_tanh_at_final,
            final_bias=self.use_bias_at_final,
        )


def _load_meta(
    factory: Callable[[], _M],
    state: dict[str, Tensor],
    device: torch.device,
    dtype: torch.dtype,
    *,
    default_dtype: torch.dtype | None = None,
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
    cache = str(cache_directory)
    shared = ["gpt.pth", "s2mel.pth", "wav2vec2bert_stats.pt", "feat1.pt", "feat2.pt", "qwen0.6bemo4-merge/*"]
    if version == "2.0":
        main = Path(snapshot_download("IndexTeam/IndexTTS-2", cache_dir=cache, allow_patterns=["bpe.model", *shared]))
        semantic_codec: Path | None = Path(
            hf_hub_download("amphion/MaskGCT", "semantic_codec/model.safetensors", cache_dir=cache, tqdm_class=StreamedModelProgress)
        )
    else:
        main = Path(
            snapshot_download(
                "IndexTeam/IndexTTS-2.5",
                cache_dir=cache,
                allow_patterns=["codec.pth", "multilingual_zh_ja_yue_char_del.tiktoken", *shared],
            )
        )
        semantic_codec = None
    w2v_bert = Path(
        snapshot_download("facebook/w2v-bert-2.0", cache_dir=cache, allow_patterns=["config.json", "model.safetensors", "preprocessor_config.json"])
    )
    speaker_encoder = Path(
        hf_hub_download("funasr/campplus", "campplus_cn_common.bin", cache_dir=cache, tqdm_class=StreamedModelProgress)
    )
    vocoder = Path(
        snapshot_download("nvidia/bigvgan_v2_22khz_80band_256x", cache_dir=cache, allow_patterns=["config.json", "bigvgan_generator.pt"])
    )
    return ModelPaths(version, main, w2v_bert, semantic_codec, speaker_encoder, vocoder)


@cache
def load_models(paths: ModelPaths, device: torch.device, dtype: torch.dtype) -> IndexModels:
    is_v25 = paths.version == "2.5"
    rt_dtype = torch.float32 if is_v25 else dtype
    feature_extractor = SeamlessM4TFeatureExtractor.from_pretrained(paths.w2v_bert, local_files_only=True)
    semantic_model = Wav2Vec2BertModel.from_pretrained(
        paths.w2v_bert, local_files_only=True, dtype=rt_dtype, device_map=device
    ).eval()
    stats = _load_state_dict(paths.main / "wav2vec2bert_stats.pt")
    semantic_mean = stats["mean"].to(device=device, dtype=rt_dtype)
    semantic_std = torch.sqrt(stats["var"]).to(device=device, dtype=rt_dtype)

    if is_v25:
        semantic_codec: RepCodec | EnhancedCodec = _load_meta(
            EnhancedCodec, _load_state_dict(paths.main / "codec.pth", "model"), device, rt_dtype
        )
    else:
        if paths.semantic_codec is None:
            raise ValueError("IndexTTS 2.0 requires a semantic codec checkpoint path")
        semantic_codec = _load_meta(
            RepCodec, load_file(paths.semantic_codec, device=str(device)), device, rt_dtype
        )

    gpt = _load_meta(
        lambda: UnifiedVoice(
            layers=24, model_dim=1_280, heads=20, max_text_tokens=600, max_mel_tokens=1_815,
            mel_length_compression=1_024, number_text_tokens=60_509 if is_v25 else 12_000,
            start_text_token=0, stop_text_token=1, number_mel_codes=8_194,
            start_mel_token=8_192, stop_mel_token=8_193,
            condition_module=None if is_v25 else ConditioningConfig(512, 2_048, 8, 6, "conv2d2", 2),
            emo_condition_module=ConditioningConfig(512, 1_024, 4, 4, "conv2d2", 2),
            num_languages=len(LANGUAGES) if is_v25 else None,
            cast_emo_input=is_v25,
            version_label="IndexTTS 2.5" if is_v25 else "IndexTTS 2",
        ),
        _load_state_dict(paths.main / "gpt.pth", "model", fallback=True),
        device,
        dtype,
        default_dtype=dtype,
    )
    gpt.prepare_for_inference()

    with torch.device("meta"):
        acoustic = AcousticModel()
    acoustic.to_empty(device=device)
    acoustic_state = _load_grouped_state(paths.main / "s2mel.pth", "net")
    for name, module in acoustic.models.items():
        if name not in acoustic_state:
            raise ValueError(f"Acoustic checkpoint is missing module {name}")
        module.load_state_dict(acoustic_state[name], strict=True)
    acoustic.to(device=device, dtype=rt_dtype).eval()
    acoustic.prepare()

    speaker_encoder = _load_meta(SpeakerEncoder, _load_state_dict(paths.speaker_encoder), device, rt_dtype)
    voc_cfg = VocoderFileConfig.model_validate_json((paths.vocoder / "config.json").read_text(encoding="utf-8"))
    vocoder = _load_meta(
        lambda: Vocoder(voc_cfg.runtime_config()),
        _load_state_dict(paths.vocoder / "bigvgan_generator.pt", "generator"),
        device,
        rt_dtype,
    )

    emo_protos = tuple(_load_tensor(paths.main / "feat2.pt").to(device=device, dtype=dtype).split(_EMOTION_PROTOTYPE_COUNTS, dim=0))
    spk_protos = tuple(_load_tensor(paths.main / "feat1.pt").to(device=device, dtype=rt_dtype).split(_EMOTION_PROTOTYPE_COUNTS, dim=0))
    if len(emo_protos) != 8 or len(spk_protos) != 8:
        raise ValueError("Emotion prototype checkpoint has an invalid shape")

    tokenizer: TextTokenizer | MultilingualTextTokenizer = (
        MultilingualTextTokenizer(paths.main / "multilingual_zh_ja_yue_char_del.tiktoken", paths.main.parent / "indextts-2.5-normalizer-cache")
        if is_v25
        else TextTokenizer(paths.main / "bpe.model", paths.main.parent / "indextts-normalizer-cache")
    )
    return IndexModels(
        version=paths.version, device=device, dtype=rt_dtype, gpt_dtype=dtype,
        feature_extractor=feature_extractor, semantic_model=semantic_model,
        semantic_mean=semantic_mean, semantic_standard_deviation=semantic_std,
        semantic_codec=semantic_codec, gpt=gpt, acoustic=acoustic,
        speaker_encoder=speaker_encoder, vocoder=vocoder,
        emotion_prototypes=emo_protos, speaker_prototypes=spk_protos,
        tokenizer=tokenizer, emotion_text_model=paths.main / "qwen0.6bemo4-merge",
    )


def _load_raw(path: Path) -> object:
    return torch.load(path, map_location="cpu", weights_only=True, mmap=True)


def _load_state_dict(path: Path, key: str | None = None, fallback: bool = False) -> dict[str, Tensor]:
    loaded = _load_raw(path)
    if not isinstance(loaded, dict):
        raise ValueError(f"Checkpoint {path} must contain a mapping")
    selected = loaded.get(key) if key is not None else loaded
    if selected is None and fallback:
        selected = loaded
    if not isinstance(selected, dict):
        raise ValueError(f"Checkpoint {path} is missing state dictionary {key}")
    return _tensor_map(selected)


def _load_grouped_state(path: Path, key: str) -> dict[str, dict[str, Tensor]]:
    loaded = _load_raw(path)
    if not isinstance(loaded, dict) or not isinstance(selected := loaded.get(key), dict):
        raise ValueError(f"Checkpoint {path} is missing state group {key}")
    result: dict[str, dict[str, Tensor]] = {}
    for name, values in selected.items():
        if not isinstance(name, str) or not isinstance(values, dict):
            raise ValueError(f"Checkpoint {path} contains an invalid state group")
        result[name] = _tensor_map(values)
    return result


def _load_tensor(path: Path) -> Tensor:
    loaded = _load_raw(path)
    if not isinstance(loaded, Tensor):
        raise ValueError(f"Checkpoint {path} must contain a tensor")
    return loaded


def _tensor_map(values: dict[str, object]) -> dict[str, Tensor]:
    result: dict[str, Tensor] = {}
    for k, v in values.items():
        if not isinstance(k, str) or not isinstance(v, Tensor):
            raise ValueError("Checkpoint state dictionaries must map strings to tensors")
        result[k.removeprefix("module.")] = v
    return result
