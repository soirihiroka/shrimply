import argparse
from decimal import Decimal
from fractions import Fraction
import json
from pathlib import Path
import random
import statistics
import subprocess
import sys
from time import perf_counter_ns
from typing import Literal, TYPE_CHECKING, cast

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

if TYPE_CHECKING:
    from api.tts.index_tts.inference import SynthesisOutput as BenchmarkOutput

type ModelVersion = Literal["2", "2.5"]
type Runtime = Literal["stable", "native"]
type Precision = Literal["reduced", "float32", "float16", "bfloat16"]
NANOSECONDS_PER_SECOND = 1_000_000_000
MAXIMUM_WAVEFORM_ERROR, MINIMUM_SNR_DECIBELS = 0.03, 40.0


def _parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="Compare PyTorch and native CUDA IndexTTS inference")
    p.add_argument("--model", choices=("2", "2.5", "both"), default="both")
    p.add_argument("--runtime", choices=("stable", "native", "compare-native"), default="compare-native", help="stable runs PyTorch. The default runs both backends.")
    p.add_argument("--voice", type=Path)
    p.add_argument("--text", default="The quick brown fox jumps over the lazy dog.")
    p.add_argument("--language", choices=("zh", "en", "ja", "es", "ar"), default="en")
    p.add_argument("--precision", choices=("reduced", "float32", "float16", "bfloat16"), default="reduced")
    p.add_argument("--sampling", choices=("deterministic", "default"), default="deterministic")
    p.add_argument("--warmups", type=int, default=1)
    p.add_argument("--runs", type=int, default=5)
    p.add_argument("--seed", type=int, default=42)
    p.add_argument("--max-mel-tokens", type=int, default=1_500)
    p.add_argument("--profile-kernels", action="store_true")
    p.add_argument("--output", type=Path, default=Path("index-tts-benchmark"))
    p.add_argument("--worker-config", type=Path, help=argparse.SUPPRESS)
    return p


def _run_worker(config_path: Path) -> None:
    from api.media import atomic_path

    config = json.loads(config_path.read_text(encoding="utf-8"))
    if not isinstance(config, dict):
        raise ValueError("Benchmark worker configuration must be an object")
    result = _benchmark(config)
    with atomic_path(Path(config["result_path"]), ".partial") as tmp:
        tmp.write_text(json.dumps(result, indent=2), encoding="utf-8")


def _benchmark(config: dict[str, object]) -> dict[str, object]:
    from huggingface_hub.constants import HF_HUB_CACHE
    import numpy as np
    import torch

    from api import gpu
    from api.tts.index_tts import MODEL_VERSIONS, native
    from api.media import EncodedAudio, encode_wav
    from api.tts.requests import IndexLanguage, IndexModelId, IndexSampling, IndexTts2Request, SpeakerEmotion, SpeedTiming

    if not torch.cuda.is_available():
        raise RuntimeError("IndexTTS benchmarking requires CUDA")
    model, runtime, precision = cast(ModelVersion, config["model"]), cast(Runtime, config["runtime"]), cast(Precision, config["precision"])
    device = torch.device("cuda")
    dtype = gpu.inference_dtype(device, "auto" if precision == "reduced" else precision)
    torch.cuda.synchronize(device)
    t0 = perf_counter_ns()
    model_id: IndexModelId = "IndexTeam/IndexTTS-2" if model == "2" else "IndexTeam/IndexTTS-2.5"
    version = MODEL_VERSIONS[model_id]
    models = None
    if runtime == "native":
        engine = native.load(device, dtype, version=version)
        root = native.asset_path(version)
        revision = json.loads((root / (root / "current").read_text() / "manifest.json").read_text())["sources"]["main"]
    else:
        from api.tts.index_tts.inference import synthesize as synthesize_model
        from api.tts.index_tts.model_loader import download_model_paths, load_models
        paths = download_model_paths(Path(HF_HUB_CACHE), version)
        revision = paths.main.name
        torch.cuda.synchronize(device)
        t0 = perf_counter_ns()
        models = load_models(paths, device, dtype)
    torch.cuda.synchronize(device)
    load_ns = perf_counter_ns() - t0
    sampled = config["sampling"] == "default"
    request = IndexTts2Request(
        model=model_id,
        text=cast(str, config["text"]), language=None if model == "2" else cast(IndexLanguage, config["language"]),
        voice=EncodedAudio(data=Path(cast(str, config["voice"])).read_bytes()),
        emotion=SpeakerEmotion(), timing=SpeedTiming(factor=Fraction(1)),
        sampling=IndexSampling(
            do_sample=sampled, typical_sampling=False, typical_mass=0.9, top_p=0.8, top_k=30, temperature=0.8,
            length_penalty=0.0, num_beams=3 if sampled else 1, repetition_penalty=10.0, max_mel_tokens=cast(int, config["max_mel_tokens"]),
        ),
        max_text_tokens_per_segment=120, intersegment_silence=Fraction(1, 5), glossary=[],
    )

    def generate(profile: bool, noise: bytes | None = None) -> tuple[dict[str, object], BenchmarkOutput]:
        seed = cast(int, config["seed"])
        random.seed(seed)
        np.random.seed(seed)
        torch.manual_seed(seed)
        torch.cuda.manual_seed_all(seed)
        timings: dict[str, int] | None = {} if profile else None
        semantic_tokens: list[list[int]] | None = [] if profile else None
        torch.cuda.reset_peak_memory_stats(device)
        torch.cuda.synchronize(device)
        started = perf_counter_ns()
        if runtime == "native":
            from types import SimpleNamespace
            audio, rate, _, semantic_tokens = native.generate(engine, request, noise)
            output = cast("BenchmarkOutput", SimpleNamespace(waveform=torch.from_numpy(audio.copy())[None], sample_rate=rate))
        else:
            assert models is not None
            output = synthesize_model(models, request, timings=timings, semantic_tokens=semantic_tokens)
        torch.cuda.synchronize(device)
        elapsed = perf_counter_ns() - started
        samples = output.waveform.shape[-1]
        data: dict[str, object] = {
            "elapsed_nanoseconds": elapsed, "audio_samples": samples, "sample_rate": output.sample_rate,
            "rtf": {"numerator": elapsed * output.sample_rate, "denominator": samples * NANOSECONDS_PER_SECOND},
            "peak_allocated_vram": torch.cuda.max_memory_allocated(device) if runtime != "native" else None,
            "peak_reserved_vram": torch.cuda.max_memory_reserved(device) if runtime != "native" else None,
        }
        if profile:
            data.update(stages_nanoseconds=timings, semantic_tokens=semantic_tokens)
        return data, output

    first_run, output = generate(True)
    cold_ns = perf_counter_ns() - cast(int, config["started_ns"])
    for _ in range(cast(int, config["warmups"]) - 1):
        _, output = generate(False)
    if config["profile_kernels"]:
        if (cudart := torch.cuda.cudart()) is None:
            raise RuntimeError("CUDA runtime profiling is unavailable")
        cudart.cudaProfilerStart()
        try:
            _, output = generate(False)
        finally:
            cudart.cudaProfilerStop()
    profiled_run, output = generate(True)
    runs = []
    for _ in range(cast(int, config["runs"])):
        m, output = generate(False)
        runs.append(m)
    # Compare waveforms with identical acoustic noise in a separate untimed pass.
    if config["noise_path"]:
        noise_file = Path(cast(str, config["noise_path"]))
        if runtime == "stable":
            from unittest.mock import patch
            randn = torch.randn
            noise_parts: list[bytes] = []

            def capture(*args, **kwargs):
                x = randn(*args, **kwargs)
                if x.ndim == 3 and x.shape[1] == 80:
                    noise_parts.append(x.transpose(1, 2).cpu().float().numpy().tobytes())
                return x

            with patch.object(torch, "randn", capture):
                _, output = generate(False)
            noise_file.write_bytes(b"".join(noise_parts))
        else:
            _, output = generate(False, noise_file.read_bytes())
    wav_path = Path(cast(str, config["wav_path"]))
    wav_path.write_bytes(encode_wav(output.waveform.squeeze(0).contiguous().float().numpy(), output.sample_rate))
    return {
        "model": model, "runtime": runtime, "precision": str(dtype), "checkpoint_revision": revision, "cold_nanoseconds": cold_ns,
        "load_nanoseconds": load_ns, "backend": "rust+slang" if runtime == "native" else "pytorch",
        "first_run": first_run, "profiled_run": profiled_run, "runs": runs, "wav": str(wav_path),
    }


def _comparison(stable: dict[str, object], native: dict[str, object]) -> dict[str, object]:
    import numpy as np
    import soundfile

    torch_times = [cast(int, r["elapsed_nanoseconds"]) for r in cast(list[dict[str, object]], stable["runs"])]
    native_times = [cast(int, r["elapsed_nanoseconds"]) for r in cast(list[dict[str, object]], native["runs"])]
    torch_med, native_med = statistics.median_low(torch_times), statistics.median_low(native_times)
    speedup = Fraction(torch_med, native_med)
    wins = sum(n < t for t, n in zip(torch_times, native_times, strict=True))
    torch_audio, torch_rate = soundfile.read(cast(str, stable["wav"]), dtype="float32")
    native_audio, native_rate = soundfile.read(cast(str, native["wav"]), dtype="float32")
    matching_shape = torch_audio.shape == native_audio.shape
    finite = bool(np.isfinite(torch_audio).all() and np.isfinite(native_audio).all())
    max_err = snr = None
    close = False
    if matching_shape and finite:
        diff = torch_audio - native_audio
        max_err = float(np.max(np.abs(diff), initial=0.0))
        noise, signal = float(np.sum(np.square(diff), dtype=np.float64)), float(np.sum(np.square(torch_audio), dtype=np.float64))
        snr = None if noise == 0 else (float(10 * np.log10(signal / noise)) if signal > 0 else -float("inf"))
        close = max_err <= MAXIMUM_WAVEFORM_ERROR and (noise == 0 or (snr is not None and snr >= MINIMUM_SNR_DECIBELS))
    return {
        "stable_median_nanoseconds": torch_med, "native_median_nanoseconds": native_med,
        "speedup": {"numerator": speedup.numerator, "denominator": speedup.denominator},
        "native_wins": wins, "paired_runs": len(torch_times),
        "clear_runtime_win": native_med < torch_med and wins * 5 >= len(torch_times) * 4,
        "semantic_tokens_match": cast(dict[str, object], stable["profiled_run"])["semantic_tokens"] == cast(dict[str, object], native["profiled_run"])["semantic_tokens"],
        "sample_rates_match": torch_rate == native_rate, "waveform_shapes_match": matching_shape, "finite_audio": finite,
        "waveform_close": close, "maximum_absolute_error": max_err, "snr_decibels": snr,
    }


def _main(args: argparse.Namespace) -> None:
    if args.voice is None or args.warmups < 1 or args.runs < 1 or not 1 <= args.max_mel_tokens <= 1_815:
        raise ValueError("Invalid benchmark arguments (--voice required, positive warmups/runs, 1<=max-mel-tokens<=1815)")
    voice = args.voice.expanduser().resolve()
    if not voice.is_file():
        raise FileNotFoundError(voice)
    output = args.output.expanduser().resolve()
    output.mkdir(parents=True, exist_ok=True)
    models: tuple[ModelVersion, ...] = ("2", "2.5") if args.model == "both" else (args.model,)
    runtimes: tuple[Runtime, ...] = ("stable", "native") if args.runtime == "compare-native" else (args.runtime,)
    noise_file = output / ".acoustic-noise.f32" if args.runtime == "compare-native" and args.sampling == "deterministic" else None
    results: list[dict[str, object]] = []
    comparisons: list[dict[str, object]] = []
    for model in models:
        for runtime in runtimes:
            stem = f"index-tts-{model.replace('.', '-')}-{runtime}"
            cfg_path, res_path = output / f".{stem}.json", output / f"{stem}.json"
            cfg_path.write_text(json.dumps({
                "started_ns": perf_counter_ns(), "noise_path": str(noise_file) if noise_file else None,
                "model": model, "runtime": runtime, "voice": str(voice), "text": args.text,
                "language": args.language, "precision": args.precision, "sampling": args.sampling,
                "warmups": args.warmups, "runs": args.runs, "seed": args.seed,
                "max_mel_tokens": args.max_mel_tokens, "profile_kernels": args.profile_kernels,
                "wav_path": str(output / f"{stem}.wav"), "result_path": str(res_path),
            }), encoding="utf-8")
            try:
                subprocess.run([sys.executable, str(Path(__file__).resolve()), "--worker-config", str(cfg_path)], check=True)
            finally:
                cfg_path.unlink(missing_ok=True)
            results.append(json.loads(res_path.read_text(encoding="utf-8")))

        if noise_file:
            noise_file.unlink(missing_ok=True)
        if len(runtimes) == 2:
            stable, native = results[-2:]
            if stable["checkpoint_revision"] != native["checkpoint_revision"]:
                raise ValueError("Mismatched checkpoint revisions")
            cmp = {"model": model, **_comparison(stable, native)}
            cmp["cold_win"] = cast(int, native["cold_nanoseconds"]) < cast(int, stable["cold_nanoseconds"])
            comparisons.append(cmp)
            sp = cast(dict[str, int], cmp["speedup"])
            print(f"IndexTTS {model} {Decimal(sp['numerator']) / Decimal(sp['denominator']):.3f}x, native won {cmp['native_wins']}/{cmp['paired_runs']} runs")

    (output / "summary.json").write_text(json.dumps({"results": results, "comparisons": comparisons}, indent=2), encoding="utf-8")
    if args.sampling == "deterministic" and any(
        not all(c[k] for k in ("semantic_tokens_match", "sample_rates_match", "waveform_shapes_match", "finite_audio", "waveform_close"))
        for c in comparisons
    ):
        raise RuntimeError("IndexTTS failed deterministic parity")


def main() -> None:
    args = _parser().parse_args()
    _run_worker(args.worker_config) if args.worker_config is not None else _main(args)


if __name__ == "__main__":
    main()
