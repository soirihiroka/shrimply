from dataclasses import dataclass
from functools import cache

import librosa
import torch
from torch import Tensor
from torch.nn import functional as F
import torchaudio

from api.media import AudioUpload, decode_audio as decode_media_audio


@dataclass(frozen=True, slots=True)
class Waveform:
    samples: Tensor
    sample_rate: int


def decode_audio(encoded: bytes | AudioUpload, sample_rate: int = 24_000, maximum_seconds: int = 15) -> Waveform:
    rate, decoded = decode_media_audio(encoded, sample_rate=sample_rate, maximum_seconds=maximum_seconds)
    return Waveform(torch.from_numpy(decoded), rate)


def resample(waveform: Waveform, sample_rate: int) -> Tensor:
    if waveform.sample_rate == sample_rate:
        return waveform.samples
    return torchaudio.functional.resample(waveform.samples, waveform.sample_rate, sample_rate)


def speaker_features(waveform: Waveform) -> Tensor:
    feats = torchaudio.compliance.kaldi.fbank(resample(waveform, 16_000), num_mel_bins=80, dither=0, sample_frequency=16_000)
    return feats - feats.mean(dim=0, keepdim=True)


def mel_spectrogram(waveform: Waveform, device: torch.device) -> Tensor:
    audio = resample(waveform, 22_050).to(device)
    padded = F.pad(audio.unsqueeze(1), (384, 384), mode="reflect").squeeze(1)
    spec = torch.stft(
        padded, 1_024, hop_length=256, win_length=1_024, window=_hann_window(device),
        center=False, pad_mode="reflect", normalized=False, onesided=True, return_complex=True,
    )
    return torch.log(torch.clamp(_mel_basis(device) @ torch.sqrt(spec.abs().square() + 1e-9), min=1e-5))


@cache
def _mel_basis(device: torch.device) -> Tensor:
    return torch.from_numpy(librosa.filters.mel(sr=22_050, n_fft=1_024, n_mels=80, fmin=0, fmax=None)).float().to(device)


@cache
def _hann_window(device: torch.device) -> Tensor:
    return torch.hann_window(1_024, device=device)
