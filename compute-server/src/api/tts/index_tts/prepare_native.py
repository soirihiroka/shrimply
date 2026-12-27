"""CPU conversion, imported only when native assets need preparation."""
from hashlib import sha256
import json
from pathlib import Path
import shutil
from tempfile import TemporaryDirectory

from huggingface_hub.constants import HF_HUB_CACHE
from safetensors.torch import save_file
import torch
import fugashi
import unidic_lite
from torch import Tensor

from api.media import atomic_path
from api.nn import WeightNormLayer
from api.tts.catalog import INDEX_REFERENCE_RATE, INDEX_SAMPLE_RATE
from . import IndexVersion
from .model_loader import ModelPaths, download_model_paths, load_models
from .text import MultilingualTextTokenizer, build_normalization_engines, build_spanish_normalizer


def export(output: Path, version: IndexVersion = "2.5") -> None:
    paths = download_model_paths(Path(HF_HUB_CACHE), version)
    revisions = {"main": paths.main.name, "bert": paths.w2v_bert.name, "speaker": paths.speaker_encoder.parent.name,
                 "vocoder": paths.vocoder.name}
    if paths.semantic_codec is not None:
        revisions["codec"] = paths.semantic_codec.parents[1].name
    revision = sha256(json.dumps(revisions, sort_keys=True).encode() + Path(__file__).read_bytes()).hexdigest()
    destination = output / revision
    with TemporaryDirectory(dir=output) as tmp:
        directory = Path(tmp)
        convert(paths, directory)
        files = {str(f.relative_to(directory)): f.stat().st_size for f in directory.rglob("*") if f.is_file()}
        (directory / "manifest.json").write_text(json.dumps({"version": 1, "sources": revisions, "files": files}))
        if destination.exists():
            # Keep any existing mmap valid for workers that opened the previous bundle.
            revision = sha256(directory.name.encode()).hexdigest()
            destination = output / revision
        directory.rename(destination)
    with atomic_path(output / "current") as tmp:
        tmp.write_text(revision)


@torch.inference_mode()
def convert(paths: ModelPaths, out: Path) -> None:
    import torchaudio.functional.functional as audio
    import torchaudio.compliance.kaldi as kaldi
    import math
    from api.tts.audio_features import _mel_basis
    from .acoustic import DiffusionTransformer

    models = load_models(paths, torch.device("cpu"), torch.float32)
    tensors: dict[str, Tensor] = {}
    for prefix, module in (("g", models.gpt), ("s", models.speaker_encoder), ("b", models.semantic_model),
                           ("a", models.acoustic), ("v", models.vocoder), ("c", models.semantic_codec)):
        for name, child in module.named_modules():
            if isinstance(child, WeightNormLayer):
                tensors[f"{prefix}.{name}.weight"] = child._weight().contiguous()
            if isinstance(child, DiffusionTransformer):
                assert child.transformer._rotations is not None
                tensors["rot"] = child.transformer._rotations.contiguous()
        for name, x in module.state_dict().items():
            if name.endswith(("weight_v", "weight_g", "num_batches_tracked")) or not x.is_floating_point():
                continue
            if prefix == "g" and name.startswith(("inference_model.", "text_head.", "gpt.wte.")):
                continue
            if prefix == "b" and name.startswith("encoder.layers.") and int(name.split(".")[2]) >= 17:
                continue
            if prefix == "c" and name.startswith(("encoder.", "down.", "quantizer.quantizers.0.in_project.") if paths.version == "2.5" else ("decoder.",)):
                continue
            if prefix == "g" and name.startswith("gpt.h.") and name.endswith(".weight") and x.ndim == 2:
                x = x.T
            tensors[f"{prefix}.{name}"] = x.float().contiguous()
    tensors.update(mean=models.semantic_mean, std=models.semantic_standard_deviation,
                   emotions=torch.cat(models.emotion_prototypes), styles=torch.cat(models.speaker_prototypes))
    tensors["fbank"] = torch.tensor(models.feature_extractor.mel_filters.T.copy(), dtype=torch.float32)
    tensors["povey"] = torch.tensor(models.feature_extractor.window, dtype=torch.float32)
    tensors["speaker_bank"] = kaldi.get_mel_banks(80, 512, 16000, 20, 0, 100, -500, 1)[0]
    tensors["mel"] = _mel_basis(torch.device("cpu"))
    tensors["hann"] = torch.hann_window(1024)
    for rate in (16000, INDEX_SAMPLE_RATE):
        kernel, _ = audio._get_sinc_resample_kernel(INDEX_REFERENCE_RATE, rate, math.gcd(INDEX_REFERENCE_RATE, rate))
        tensors[f"resample{rate}"] = kernel.squeeze(1)
    for key, x in list(tensors.items()):
        if x.ndim == 3 and key.endswith(".weight") and not key.startswith("v.ups."):
            tensors[key] = x.transpose(1, 2).contiguous()
    save_file(tensors, out / "model.safetensors")
    del tensors
    qwen = models.emotion_text_model
    for filename in ("tokenizer.json", "model.safetensors"):
        shutil.copyfile(qwen / filename, out / ("emotion-" + filename))
    if paths.version == "2.0":
        shutil.copyfile(paths.main / "bpe.model", out / "bpe.model")
        return
    tokenizer = models.tokenizer
    assert isinstance(tokenizer, MultilingualTextTokenizer)
    enc = tokenizer._encoding
    (out / "bpe.json").write_text(json.dumps({"pattern": enc._pat_str, "special": enc._special_tokens,
        "ranks": [list(tok) for tok in sorted(enc._mergeable_ranks, key=enc._mergeable_ranks.__getitem__)]}))
    for lang, normalizer in zip(("zh", "en"), build_normalization_engines(out / "temp"), strict=True):
        assert normalizer.tagger is not None and normalizer.verbalizer is not None
        normalizer.tagger.write(str(out / f"{lang}.tag"))
        normalizer.verbalizer.write(str(out / f"{lang}.verbalize"))
        (out / f"{lang}.json").write_text(json.dumps(normalizer.token_parser().orders))
    es = build_spanish_normalizer(out / "temp")
    es.tagger.fst.write(str(out / "es.tag"))
    es.verbalizer.fst.write(str(out / "es.verbalize"))
    shutil.rmtree(out / "temp")
    mecab = next(Path(fugashi.__file__).resolve().parents[1].glob("fugashi.libs/libmecab*.so*"))
    shutil.copyfile(mecab, out / "libmecab.so")
    shutil.copytree(unidic_lite.DICDIR, out / "dicdir")
