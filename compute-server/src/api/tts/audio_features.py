from dataclasses import dataclass

import librosa
import torch
from torch import Tensor
from torch.nn import functional as F
import torchaudio

from api.gpu import worker_cache
from api.media import AudioUpload, decode_audio as decode_media_audio
from api.tts.catalog import INDEX_HOP_LENGTH, INDEX_REFERENCE_RATE, INDEX_REFERENCE_SECONDS, INDEX_SAMPLE_RATE


@dataclass(frozen=True, slots=True)
class Waveform:
    samples: Tensor
    sample_rate: int


def decode_audio(encoded: bytes | AudioUpload, sample_rate: int = INDEX_REFERENCE_RATE, maximum_seconds: int = INDEX_REFERENCE_SECONDS) -> Waveform:
    rate, decoded = decode_media_audio(encoded, sample_rate=sample_rate, maximum_seconds=maximum_seconds)
    return Waveform(torch.from_numpy(decoded), rate)


def resample(waveform: Waveform, sample_rate: int) -> Tensor:
    return waveform.samples if waveform.sample_rate == sample_rate else torchaudio.functional.resample(waveform.samples, waveform.sample_rate, sample_rate)


def speaker_features(waveform: Waveform) -> Tensor:
    feats = torchaudio.compliance.kaldi.fbank(resample(waveform, 16_000), num_mel_bins=80, dither=0, sample_frequency=16_000)
    return feats - feats.mean(dim=0, keepdim=True)


def mel_spectrogram(waveform: Waveform, device: torch.device, *, sample_rate: int = INDEX_SAMPLE_RATE, n_mels: int = 80) -> Tensor:
    padded = F.pad(resample(waveform, sample_rate).to(device).unsqueeze(1), (384, 384), mode="reflect").squeeze(1)
    spec = torch.stft(
        padded, 1_024, hop_length=INDEX_HOP_LENGTH, win_length=1_024, window=_hann_window(device),
        center=False, pad_mode="reflect", normalized=False, onesided=True, return_complex=True,
    )
    return torch.log(torch.clamp(_mel_basis(device, sample_rate, n_mels) @ torch.sqrt(spec.abs().square() + 1e-9), min=1e-5))


@worker_cache()
def _mel_basis(device: torch.device, sample_rate: int = INDEX_SAMPLE_RATE, n_mels: int = 80) -> Tensor:
    return torch.from_numpy(librosa.filters.mel(sr=sample_rate, n_fft=1_024, n_mels=n_mels, fmin=0, fmax=None)).float().to(device)


@worker_cache()
def _hann_window(device: torch.device) -> Tensor:
    return torch.hann_window(1_024, device=device)
