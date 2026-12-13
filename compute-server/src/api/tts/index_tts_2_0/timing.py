from fractions import Fraction

import torch
from torch import Tensor


def _true_runs(mask: Tensor) -> list[tuple[int, int]]:
    runs: list[tuple[int, int]] = []
    n, i = mask.numel(), 0
    while i < n:
        if not bool(mask[i]):
            i += 1
            continue
        end = i + 1
        while end < n and bool(mask[end]):
            end += 1
        runs.append((i, end))
        i = end
    return runs


def allocate_duration_frames(
    duration: Fraction, intersegment_silence: Fraction, segment_weights: list[int],
    sample_rate: int = 22_050, hop_length: int = 256,
) -> list[int]:
    if not segment_weights or any(w < 1 for w in segment_weights):
        raise ValueError("Duration allocation requires non-empty text segments")
    speech = duration - intersegment_silence * (len(segment_weights) - 1)
    if speech <= 0:
        raise ValueError("Duration is too short for the intersegment silence")
    total_frames = round(speech * sample_rate / hop_length)
    if total_frames < len(segment_weights):
        raise ValueError("Duration cannot allocate one frame to every text segment")
    weight_sum = sum(segment_weights)
    result, prev, cum = [], 0, 0
    for w in segment_weights:
        cum += w
        boundary = round(Fraction(total_frames * cum, weight_sum))
        result.append(boundary - prev)
        prev = boundary
    if min(result) < 1:
        raise ValueError("Duration is too short for the relative segment sizes")
    return result


def frames_for_speed(natural_frames: int, speed_factor: Fraction) -> int:
    if natural_frames < 1 or speed_factor <= 0:
        raise ValueError("Natural frames and speed factor must be positive")
    return max(1, round(Fraction(natural_frames, 1) / speed_factor))


def effective_speed_factor(natural_samples: int, final_samples: int) -> Fraction:
    if natural_samples < 1 or final_samples < 1:
        raise ValueError("Audio lengths must be positive")
    return Fraction(natural_samples, final_samples)


def low_energy_token_mask(
    waveform: Tensor, token_count: int, sample_rate: int = 22_050,
    minimum_silence: Fraction = Fraction(2, 25),
    relative_threshold_db: float = 35.0, absolute_threshold_db: float = -45.0,
) -> Tensor:
    if token_count < 1:
        raise ValueError("Token count must be positive")
    samples = waveform.detach().float().reshape(-1)
    if samples.numel() == 0:
        return torch.zeros(token_count, dtype=torch.bool, device=waveform.device)
    bounds = torch.linspace(0, samples.numel(), token_count + 1, device=samples.device).round().long()
    rms = torch.tensor(
        [samples[int(bounds[i]) : max(int(bounds[i]) + 1, int(bounds[i + 1]))].square().mean().sqrt() for i in range(token_count)],
        device=samples.device,
    )
    db = 20 * torch.log10(rms.clamp_min(1e-7))
    candidates = db < max(float(db.max()) - relative_threshold_db, absolute_threshold_db)
    min_run = max(1, round(minimum_silence * sample_rate * token_count / samples.numel()))
    result = torch.zeros_like(candidates)
    for start, end in _true_runs(candidates):
        if end - start >= min_run:
            result[start:end] = True
    return result


def allocate_silence_aware_durations(
    natural_frames: int, target_frames: int, silence_mask: Tensor,
    minimum_frames_per_silence_run: float = 2.0, silence_expansion_weight: float = 4.0,
) -> Tensor:
    n = silence_mask.numel()
    if n < 1 or target_frames < 1:
        raise ValueError("Duration allocation requires positive token and frame counts")
    durations = torch.full((n,), natural_frames / n, dtype=torch.float32, device=silence_mask.device)
    delta = float(target_frames - natural_frames)
    if delta == 0 or not bool(silence_mask.any()):
        return durations * (target_frames / durations.sum())
    if delta > 0:
        weights = torch.ones_like(durations)
        weights[silence_mask] = silence_expansion_weight
        durations += delta * weights / weights.sum()
        return durations * (target_frames / durations.sum())
    remove = -delta
    runs = [(s, e, max(0.0, float(durations[s:e].sum()) - minimum_frames_per_silence_run)) for s, e in _true_runs(silence_mask)]
    capacity = sum(r[2] for r in runs)
    silence_cut = min(remove, capacity)
    if capacity > 0:
        for s, e, removable in runs:
            total = durations[s:e].sum()
            durations[s:e] *= (total - silence_cut * removable / capacity) / total
    if remove - silence_cut > 0:
        durations *= (durations.sum() - (remove - silence_cut)) / durations.sum()
    return durations * (target_frames / durations.sum())


def warp_embeddings(embeddings: Tensor, token_durations: Tensor, target_frames: int) -> Tensor:
    if embeddings.ndim != 3 or embeddings.size(0) != 1:
        raise ValueError("Embedding warping requires shape [1, time, channels]")
    if embeddings.size(1) != token_durations.numel():
        raise ValueError("Token durations must match the embedding sequence")
    positions = torch.arange(target_frames, device=embeddings.device, dtype=token_durations.dtype) + 0.5
    return embeddings.index_select(1, torch.searchsorted(token_durations.cumsum(0), positions).clamp_max(embeddings.size(1) - 1))
