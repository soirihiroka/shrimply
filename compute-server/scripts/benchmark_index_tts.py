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
    from api.tts.index_tts_2_0.inference import SynthesisOutput as BenchmarkOutput

type ModelVersion = Literal["2", "2.5"]
type Runtime = Literal["stable", "beta"]
type Precision = Literal["reduced", "float32", "float16", "bfloat16"]
NANOSECONDS_PER_SECOND = 1_000_000_000
MAXIMUM_WAVEFORM_ERROR, MINIMUM_SNR_DECIBELS = 0.03, 40.0


def _parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="Benchmark the local IndexTTS Stable and Beta runtimes")
    p.add_argument("--model", choices=("2", "2.5", "both"), default="both")
    p.add_argument("--runtime", choices=("stable", "beta", "both"), default="both")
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
    from api.media import EncodedAudio, encode_wav
    from api.tts.index_beta import prepare_index_beta
    from api.tts.index_tts_2_0.inference import synthesize as synthesize_model
    from api.tts.index_tts_2_0.model_loader import download_model_paths, load_models
    from api.tts.requests import IndexLanguage, IndexSampling, IndexTts2Request, SpeakerEmotion, SpeedTiming

    if not torch.cuda.is_available():
        raise RuntimeError("IndexTTS benchmarking requires CUDA")
    model, runtime, precision = cast(ModelVersion, config["model"]), cast(Runtime, config["runtime"]), cast(Precision, config["precision"])
    device = torch.device("cuda")
    dtype = gpu.inference_dtype(device, "auto" if precision == "reduced" else precision)
    paths = download_model_paths(Path(HF_HUB_CACHE), "2.0" if model == "2" else "2.5")
    torch.cuda.synchronize(device)
    t0 = perf_counter_ns()
    models = load_models(paths, device, dtype)
    torch.cuda.synchronize(device)
    load_ns = perf_counter_ns() - t0
    prep_ns = 0
    if runtime == "beta":
        t0 = perf_counter_ns()
        prepare_index_beta(models)
        torch.cuda.synchronize(device)
        prep_ns = perf_counter_ns() - t0

    sampled = config["sampling"] == "default"
    request = IndexTts2Request(
        model="IndexTeam/IndexTTS-2" if model == "2" else "IndexTeam/IndexTTS-2.5",
        text=cast(str, config["text"]), language=None if model == "2" else cast(IndexLanguage, config["language"]),
        voice=EncodedAudio(data=Path(cast(str, config["voice"])).read_bytes()),
        emotion=SpeakerEmotion(), timing=SpeedTiming(factor=Fraction(1)),
        sampling=IndexSampling(
            do_sample=sampled, typical_sampling=False, typical_mass=0.9, top_p=0.8, top_k=30, temperature=0.8,
            length_penalty=0.0, num_beams=3 if sampled else 1, repetition_penalty=10.0, max_mel_tokens=cast(int, config["max_mel_tokens"]),
        ),
        max_text_tokens_per_segment=120, intersegment_silence=Fraction(1, 5), glossary=[],
    )

    def generate(profile: bool) -> tuple[dict[str, object], BenchmarkOutput]:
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
        output = synthesize_model(models, request, timings=timings, semantic_tokens=semantic_tokens)
        torch.cuda.synchronize(device)
        elapsed = perf_counter_ns() - started
        samples = output.waveform.shape[-1]
        data: dict[str, object] = {
            "elapsed_nanoseconds": elapsed, "audio_samples": samples, "sample_rate": output.sample_rate,
            "rtf": {"numerator": elapsed * output.sample_rate, "denominator": samples * NANOSECONDS_PER_SECOND},
            "peak_allocated_vram": torch.cuda.max_memory_allocated(device),
            "peak_reserved_vram": torch.cuda.max_memory_reserved(device),
        }
        if profile:
            data.update(stages_nanoseconds=timings, semantic_tokens=semantic_tokens)
        return data, output

    first_run, output = generate(True)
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
    wav_path = Path(cast(str, config["wav_path"]))
    wav_path.write_bytes(encode_wav(output.waveform.squeeze(0).contiguous().float().numpy(), output.sample_rate))
    return {
        "model": model, "runtime": runtime, "precision": str(dtype), "checkpoint_revision": paths.main.name,
        "load_nanoseconds": load_ns, "preparation_nanoseconds": prep_ns,
        "backend": "triton+cudagraph" if runtime == "beta" else "pytorch",
        "first_run": first_run, "profiled_run": profiled_run, "runs": runs, "wav": str(wav_path),
    }


def _comparison(stable: dict[str, object], beta: dict[str, object]) -> dict[str, object]:
    import numpy as np
    import soundfile

    s_times = [cast(int, r["elapsed_nanoseconds"]) for r in cast(list[dict[str, object]], stable["runs"])]
    b_times = [cast(int, r["elapsed_nanoseconds"]) for r in cast(list[dict[str, object]], beta["runs"])]
    s_med, b_med = statistics.median_low(s_times), statistics.median_low(b_times)
    speedup = Fraction(s_med, b_med)
    wins = sum(b < s for s, b in zip(s_times, b_times, strict=True))
    s_audio, s_rate = soundfile.read(cast(str, stable["wav"]), dtype="float32")
    b_audio, b_rate = soundfile.read(cast(str, beta["wav"]), dtype="float32")
    matching_shape = s_audio.shape == b_audio.shape
    finite = bool(np.isfinite(s_audio).all() and np.isfinite(b_audio).all())
    max_err = snr = None
    close = False
    if matching_shape and finite:
        diff = s_audio - b_audio
        max_err = float(np.max(np.abs(diff), initial=0.0))
        noise, signal = float(np.sum(np.square(diff), dtype=np.float64)), float(np.sum(np.square(s_audio), dtype=np.float64))
        snr = None if noise == 0 else (float(10 * np.log10(signal / noise)) if signal > 0 else -float("inf"))
        close = max_err <= MAXIMUM_WAVEFORM_ERROR and (noise == 0 or (snr is not None and snr >= MINIMUM_SNR_DECIBELS))
    return {
        "stable_median_nanoseconds": s_med, "beta_median_nanoseconds": b_med,
        "speedup": {"numerator": speedup.numerator, "denominator": speedup.denominator},
        "beta_wins": wins, "paired_runs": len(s_times),
        "clear_runtime_win": b_med < s_med and wins * 5 >= len(s_times) * 4,
        "semantic_tokens_match": cast(dict[str, object], stable["profiled_run"])["semantic_tokens"] == cast(dict[str, object], beta["profiled_run"])["semantic_tokens"],
        "sample_rates_match": s_rate == b_rate, "waveform_shapes_match": matching_shape, "finite_audio": finite,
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
    runtimes: tuple[Runtime, ...] = ("stable", "beta") if args.runtime == "both" else (args.runtime,)
    results: list[dict[str, object]] = []
    for model in models:
        for runtime in runtimes:
            stem = f"index-tts-{model.replace('.', '-')}-{runtime}"
            cfg_path, res_path = output / f".{stem}.json", output / f"{stem}.json"
            cfg_path.write_text(json.dumps({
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

    comparisons: list[dict[str, object]] = []
    if set(runtimes) == {"stable", "beta"}:
        for model in models:
            stable = next(r for r in results if r["model"] == model and r["runtime"] == "stable")
            beta = next(r for r in results if r["model"] == model and r["runtime"] == "beta")
            cmp = {"model": model, **_comparison(stable, beta)}
            comparisons.append(cmp)
            sp = cast(dict[str, int], cmp["speedup"])
            print(f"IndexTTS {model}: {Decimal(sp['numerator']) / Decimal(sp['denominator']):.3f}x, Beta won {cmp['beta_wins']}/{cmp['paired_runs']} runs")

    (output / "summary.json").write_text(json.dumps({"results": results, "comparisons": comparisons}, indent=2), encoding="utf-8")
    if args.sampling == "deterministic" and any(
        not all(c[k] for k in ("semantic_tokens_match", "sample_rates_match", "waveform_shapes_match", "finite_audio", "waveform_close"))
        for c in comparisons
    ):
        raise RuntimeError("IndexTTS Beta failed deterministic parity")


def main() -> None:
    args = _parser().parse_args()
    _run_worker(args.worker_config) if args.worker_config is not None else _main(args)


if __name__ == "__main__":
    main()
