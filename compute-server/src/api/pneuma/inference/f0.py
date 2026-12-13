import logging
from functools import lru_cache
from math import log
from pathlib import Path
from typing import Any, Literal
from urllib.request import urlretrieve

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F
from huggingface_hub import hf_hub_download
from librosa.filters import mel as librosa_mel
from safetensors.torch import load_file, load_model, save_file

from api.pneuma.inference.runtime import (
    LEGACY_RVC_REPO_ID,
    PitchMethod,
    autocast,
    get_device,
    model_cache_dir,
    prepare_model,
    resolve_safetensors_asset,
    to_half_or_float,
)

logger = logging.getLogger("shrimply.pneuma")
RMVPE_MODEL_PATH = model_cache_dir("rmvpe") / "rmvpe.safetensors"
SWIFT_F0_MODEL_PATH = model_cache_dir("swift-f0") / "model.safetensors"
SWIFT_F0_ONNX_URL = "https://github.com/lars76/swift-f0/raw/refs/heads/main/swift_f0/model.onnx"


class BiGRU(nn.Module):
    def __init__(self, input_features: int, hidden_features: int, num_layers: int) -> None:
        super().__init__()
        self.gru = nn.GRU(
            input_features, hidden_features, num_layers=num_layers, batch_first=True, bidirectional=True
        )

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return self.gru(x)[0]


class ConvBlockRes(nn.Module):
    def __init__(self, in_ch: int, out_ch: int, momentum: float = 0.01) -> None:
        super().__init__()
        self.conv = nn.Sequential(
            nn.Conv2d(in_ch, out_ch, (3, 3), padding=(1, 1), bias=False),
            nn.BatchNorm2d(out_ch, momentum=momentum),
            nn.ReLU(),
            nn.Conv2d(out_ch, out_ch, (3, 3), padding=(1, 1), bias=False),
            nn.BatchNorm2d(out_ch, momentum=momentum),
            nn.ReLU(),
        )
        if in_ch != out_ch:
            self.shortcut = nn.Conv2d(in_ch, out_ch, (1, 1))

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return self.conv(x) + (self.shortcut(x) if hasattr(self, "shortcut") else x)


class ResEncoderBlock(nn.Module):
    def __init__(
        self, in_ch: int, out_ch: int, kernel_size: tuple[int, int] | None, n_blocks: int = 1
    ) -> None:
        super().__init__()
        self.conv = nn.ModuleList(
            [ConvBlockRes(in_ch if i == 0 else out_ch, out_ch) for i in range(n_blocks)]
        )
        self.kernel_size = kernel_size
        if kernel_size is not None:
            self.pool = nn.AvgPool2d(kernel_size=kernel_size)

    def forward(self, x: torch.Tensor) -> Any:
        for conv in self.conv:
            x = conv(x)
        return (x, self.pool(x)) if self.kernel_size is not None else x


class _RMVPEEncoder(nn.Module):
    def __init__(self, in_ch: int, n_enc: int, kernel_size: tuple[int, int], n_blocks: int, out_ch: int = 16) -> None:
        super().__init__()
        self.bn = nn.BatchNorm2d(in_ch, momentum=0.01)
        self.layers = nn.ModuleList()
        for _ in range(n_enc):
            self.layers.append(ResEncoderBlock(in_ch, out_ch, kernel_size, n_blocks))
            in_ch, out_ch = out_ch, out_ch * 2
        self.out_channel = out_ch

    def forward(self, x: torch.Tensor) -> tuple[torch.Tensor, list[torch.Tensor]]:
        x = self.bn(x)
        skips: list[torch.Tensor] = []
        for layer in self.layers:
            t, x = layer(x)
            skips.append(t)
        return x, skips


class _RMVPEIntermediate(nn.Module):
    def __init__(self, in_ch: int, out_ch: int, n_inters: int, n_blocks: int) -> None:
        super().__init__()
        self.layers = nn.ModuleList(
            [ResEncoderBlock(in_ch if i == 0 else out_ch, out_ch, None, n_blocks) for i in range(n_inters)]
        )

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        for layer in self.layers:
            x = layer(x)
        return x


class ResDecoderBlock(nn.Module):
    def __init__(self, in_ch: int, out_ch: int, stride: tuple[int, int], n_blocks: int = 1) -> None:
        super().__init__()
        out_pad = (0, 1) if stride == (1, 2) else (1, 1)
        self.conv1 = nn.Sequential(
            nn.ConvTranspose2d(in_ch, out_ch, (3, 3), stride=stride, padding=(1, 1), output_padding=out_pad, bias=False),
            nn.BatchNorm2d(out_ch, momentum=0.01),
            nn.ReLU(),
        )
        self.conv2 = nn.ModuleList(
            [ConvBlockRes(out_ch * 2 if i == 0 else out_ch, out_ch) for i in range(n_blocks)]
        )

    def forward(self, x: torch.Tensor, skip: torch.Tensor) -> torch.Tensor:
        x = torch.cat((self.conv1(x), skip), dim=1)
        for conv in self.conv2:
            x = conv(x)
        return x


class _RMVPEDecoder(nn.Module):
    def __init__(self, in_ch: int, n_dec: int, stride: tuple[int, int], n_blocks: int) -> None:
        super().__init__()
        self.layers = nn.ModuleList()
        for _ in range(n_dec):
            out_ch = in_ch // 2
            self.layers.append(ResDecoderBlock(in_ch, out_ch, stride, n_blocks))
            in_ch = out_ch

    def forward(self, x: torch.Tensor, skips: list[torch.Tensor]) -> torch.Tensor:
        for i, layer in enumerate(self.layers):
            x = layer(x, skips[-1 - i])
        return x


class DeepUnet(nn.Module):
    def __init__(self, kernel_size: tuple[int, int], n_blocks: int) -> None:
        super().__init__()
        self.encoder = _RMVPEEncoder(1, 5, kernel_size, n_blocks, 16)
        self.intermediate = _RMVPEIntermediate(self.encoder.out_channel // 2, self.encoder.out_channel, 4, n_blocks)
        self.decoder = _RMVPEDecoder(self.encoder.out_channel, 5, kernel_size, n_blocks)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        x, skips = self.encoder(x)
        return self.decoder(self.intermediate(x), skips)


class E2E(nn.Module):
    def __init__(self, n_blocks: int, n_gru: int, kernel_size: tuple[int, int]) -> None:
        super().__init__()
        self.unet = DeepUnet(kernel_size, n_blocks)
        self.cnn = nn.Conv2d(16, 3, (3, 3), padding=(1, 1))
        layers: list[nn.Module] = (
            [BiGRU(3 * 128, 256, n_gru), nn.Linear(512, 360)] if n_gru else [nn.Linear(3 * 128, 360)]
        )
        self.fc = nn.Sequential(*layers, nn.Dropout(0.25), nn.Sigmoid())

    def forward(self, mel: torch.Tensor) -> torch.Tensor:
        x = self.cnn(self.unet(mel.transpose(-1, -2).unsqueeze(1)))
        return self.fc(x.transpose(1, 2).flatten(-2))


class MelSpectrogram(nn.Module):
    mel_basis: torch.Tensor

    def __init__(self, is_half: bool) -> None:
        super().__init__()
        self.hann_window: dict[torch.device, torch.Tensor] = {}
        basis = librosa_mel(sr=16000, n_fft=1024, n_mels=128, fmin=30.0, fmax=8000.0, htk=True)
        self.register_buffer("mel_basis", torch.from_numpy(basis).float())
        self.win_length = 1024
        self.is_half = is_half

    def forward(self, audio: torch.Tensor) -> torch.Tensor:
        win = self.hann_window.setdefault(audio.device, torch.hann_window(1024, device=audio.device))
        fft = torch.stft(audio, n_fft=1024, hop_length=160, win_length=1024, window=win, center=True, return_complex=True)
        mag = torch.sqrt(fft.real.pow(2) + fft.imag.pow(2))
        mel_out = to_half_or_float(torch.matmul(self.mel_basis, mag), self.is_half, "mel spectrogram")
        return torch.log(torch.clamp(mel_out, min=1e-5))


class RMVPE:
    def __init__(self, is_half: bool) -> None:
        def _convert(legacy: Path, dst: Path) -> Path:
            save_file(torch.load(legacy, map_location="cpu", weights_only=False), dst)
            legacy.unlink(missing_ok=True)
            return dst

        model_path = resolve_safetensors_asset(
            safetensors_path=RMVPE_MODEL_PATH,
            convert_legacy=_convert,
            asset_name="RMVPE",
            download_legacy=lambda d: Path(
                hf_hub_download(repo_id=LEGACY_RVC_REPO_ID, filename="rmvpe.pt", local_dir=d)
            ),
        )
        self.is_half = is_half
        self.mel_extractor = prepare_model(MelSpectrogram(is_half))
        model = E2E(4, 1, (2, 2))
        model.load_state_dict(load_file(model_path, device="cpu"))
        model = model.to(get_device())
        model = model.half() if is_half else model.float()
        self.model: nn.Module = prepare_model(model)
        self.cents_mapping = F.pad(20 * torch.arange(360, dtype=torch.float32) + 1997.3794084376191, (4, 4))

    def mel2hidden(self, mel: torch.Tensor) -> torch.Tensor:
        with torch.inference_mode(), autocast():
            n_frames = mel.shape[-1]
            n_pad = 32 * ((n_frames - 1) // 32 + 1) - n_frames
            if n_pad > 0:
                mel = F.pad(mel, (0, n_pad), mode="constant")
            hidden = self.model(to_half_or_float(mel, self.is_half, "mel spectrogram"))
            return hidden[:, :n_frames]

    def decode(self, hidden: torch.Tensor, thred: float = 0.03) -> torch.Tensor:
        salience = hidden.float()
        center = torch.argmax(salience, dim=1) + 4
        salience = F.pad(salience, (4, 4))
        idx = center.unsqueeze(1) + torch.arange(-4, 5, device=salience.device).unsqueeze(0)
        win_sal = torch.gather(salience, 1, idx)
        win_cents = self.cents_mapping.to(device=salience.device, dtype=salience.dtype)[idx]
        w_sum = win_sal.sum(dim=1)
        cents = torch.where(w_sum > 0, (win_sal * win_cents).sum(dim=1) / w_sum, torch.zeros_like(w_sum))
        cents = torch.where(salience.max(dim=1).values <= thred, torch.zeros_like(cents), cents)
        f0 = 10 * (2 ** (cents / 1200))
        return torch.where(f0 == 10, torch.zeros_like(f0), f0).float()

    def infer_from_audio(self, audio: torch.Tensor, thred: float = 0.03) -> torch.Tensor:
        device = get_device()
        audio = audio.detach().to(device=device, dtype=torch.float32)
        sr, hop, chunk_s, overlap_s = 16000, 160, 60, 2
        chunk_frames, overlap_frames = chunk_s * sr // hop, overlap_s * sr // hop
        audio_len = audio.size(0)
        if audio_len < chunk_frames * hop:
            return self.decode(self.mel2hidden(self.mel_extractor(audio.unsqueeze(0))).squeeze(0), thred)

        parts: list[torch.Tensor] = []
        start = 0
        stride = (chunk_s - overlap_s) * sr
        while start < audio_len:
            chunk = audio[start : min(start + chunk_s * sr, audio_len)]
            if len(chunk) < self.mel_extractor.win_length:
                chunk = F.pad(chunk, (0, self.mel_extractor.win_length - len(chunk)))
            parts.append(self.mel2hidden(self.mel_extractor(chunk.unsqueeze(0))).squeeze(0))
            start += stride

        final = [parts[0][: chunk_frames - overlap_frames]]
        w_prev = torch.linspace(1, 0, overlap_frames, device=device).unsqueeze(-1)
        w_curr = torch.linspace(0, 1, overlap_frames, device=device).unsqueeze(-1)
        for i in range(1, len(parts)):
            final.append(parts[i - 1][-overlap_frames:] * w_prev + parts[i][:overlap_frames] * w_curr)
            final.append(parts[i][overlap_frames : chunk_frames - overlap_frames])
        if parts and audio_len % stride != 0:
            rem = (audio_len - (start - stride)) // hop
            if rem > 0:
                final.append(parts[-1][-rem:])
        return self.decode(torch.cat(final, dim=0), thred)


class SwiftF0Torch(nn.Module):
    _stft_window: torch.Tensor
    _pitch_bin_centers: torch.Tensor

    def __init__(self, *, confidence_threshold: float = 0.9, fmin: float = 50.0, fmax: float = 1100.0) -> None:
        super().__init__()
        self.confidence_threshold, self.fmin, self.fmax = confidence_threshold, fmin, fmax
        self.register_buffer("_stft_window", torch.empty(1024, dtype=torch.float32))
        self.register_buffer("_pitch_bin_centers", torch.empty(200, dtype=torch.float32))
        self.conv_layers = nn.Sequential(
            nn.Conv2d(1, 8, 5, padding=2), nn.ReLU(),
            nn.Conv2d(8, 16, 5, padding=2), nn.ReLU(),
            nn.Conv2d(16, 32, 5, padding=2), nn.ReLU(),
            nn.Conv2d(32, 64, 5, padding=2), nn.ReLU(),
            nn.Conv2d(64, 1, 5, padding=2), nn.ReLU(),
        )
        self.freq_projection = nn.Conv1d(132, 200, kernel_size=1)

    def infer_from_audio(self, audio: torch.Tensor) -> torch.Tensor:
        if audio.ndim == 1:
            audio = audio.unsqueeze(0)
        audio = audio.to(device=self._stft_window.device, dtype=torch.float32)
        if audio.shape[-1] < 256:
            audio = F.pad(audio, (0, 256 - audio.shape[-1]))
        audio = F.pad(audio, (384, 384))
        stft = torch.stft(
            audio, n_fft=1024, hop_length=256, win_length=1024,
            window=self._stft_window.to(device=audio.device), center=False, onesided=True, return_complex=True,
        )
        spec = torch.log(stft.abs()[:, 3:135, :] + 1e-8)
        probs = torch.softmax(self.freq_projection(self.conv_layers(spec.unsqueeze(1)).squeeze(1)).transpose(1, 2), dim=-1)
        flat = probs.reshape(-1, 200)
        bins = torch.arange(200, device=audio.device)
        mask = ((bins.unsqueeze(0) - flat.argmax(-1).unsqueeze(1)).abs() <= 9).float()
        local = flat * mask
        conf = local.sum(-1)
        pitch = (local / (conf.unsqueeze(-1) + 1e-7) * self._pitch_bin_centers.to(device=audio.device)).sum(-1)
        pitch, conf = pitch.reshape(probs.shape[:2]).squeeze(0), conf.reshape(probs.shape[:2]).squeeze(0)
        voiced = (conf > self.confidence_threshold) & (pitch >= self.fmin) & (pitch <= self.fmax)
        return torch.where(voiced, pitch, torch.zeros_like(pitch))


def _load_swift_f0() -> SwiftF0Torch:
    def _convert(onnx_path: Path, dst: Path) -> Path:
        import onnx
        from onnx import numpy_helper

        inits = {i.name: i for i in onnx.load(onnx_path).graph.initializer}
        tmap = {
            "_stft_window": "onnx::STFT_171", "_pitch_bin_centers": "pitch_bin_centers",
            "conv_layers.0.weight": "onnx::Conv_152", "conv_layers.0.bias": "onnx::Conv_153",
            "conv_layers.2.weight": "onnx::Conv_155", "conv_layers.2.bias": "onnx::Conv_156",
            "conv_layers.4.weight": "onnx::Conv_158", "conv_layers.4.bias": "onnx::Conv_159",
            "conv_layers.6.weight": "onnx::Conv_161", "conv_layers.6.bias": "onnx::Conv_162",
            "conv_layers.8.weight": "onnx::Conv_164", "conv_layers.8.bias": "onnx::Conv_165",
            "freq_projection.weight": "freq_projection.weight", "freq_projection.bias": "freq_projection.bias",
        }
        state = {k: torch.from_numpy(numpy_helper.to_array(inits[v]).copy()).float() for k, v in tmap.items()}
        dst.parent.mkdir(parents=True, exist_ok=True)
        save_file(state, dst)
        onnx_path.unlink(missing_ok=True)
        return dst

    path = resolve_safetensors_asset(
        safetensors_path=SWIFT_F0_MODEL_PATH,
        convert_legacy=_convert,
        asset_name="swift-f0",
        download_legacy=lambda d: Path(urlretrieve(SWIFT_F0_ONNX_URL, d / "model.onnx")[0]),
    )
    model = SwiftF0Torch()
    load_model(model, path, device=str(get_device()))
    return model.to(get_device()).eval().requires_grad_(False)


@lru_cache(maxsize=3)
def _load_f0_model(name: Literal["rmvpe", "fcpe", "swift-f0"], is_half: bool) -> Any:
    if name == "rmvpe":
        return RMVPE(is_half=is_half)
    if name == "fcpe":
        from torchfcpe import spawn_bundled_infer_model

        return spawn_bundled_infer_model(str(get_device()))
    return _load_swift_f0()


def _linear_interp(x: torch.Tensor, xp: torch.Tensor, fp: torch.Tensor) -> torch.Tensor:
    if xp.numel() == 0:
        return torch.zeros_like(x, dtype=torch.float32)
    if xp.numel() == 1:
        return torch.zeros_like(x, dtype=torch.float32) + fp[0].float()
    x, xp, fp = x.to(device=xp.device, dtype=torch.float32), xp.float(), fp.to(device=xp.device, dtype=torch.float32)
    right = torch.searchsorted(xp.contiguous(), x.contiguous()).clamp(1, xp.numel() - 1)
    left = right - 1
    denom = torch.clamp(xp[right] - xp[left], min=torch.finfo(torch.float32).eps)
    out = fp[left] + (x - xp[left]) / denom * (fp[right] - fp[left])
    return torch.where(x >= xp[-1], fp[-1], torch.where(x <= xp[0], fp[0], out))


def _resize_and_interpolate(source: torch.Tensor, target_len: int) -> torch.Tensor:
    if target_len <= 0:
        return torch.empty(0, dtype=torch.float32, device=source.device)
    src = source.float().reshape(-1)
    if src.numel() == 0:
        return torch.zeros(target_len, dtype=torch.float32, device=source.device)
    src = torch.where(src < 0.001, torch.nan, src)
    src_pos = torch.arange(src.numel(), device=src.device, dtype=torch.float32)
    tgt_pos = torch.arange(target_len, device=src.device, dtype=torch.float32) * src.numel() / target_len
    data = torch.nan_to_num(_linear_interp(tgt_pos, src_pos, src))
    voiced = data > 0.0
    if not bool(voiced.any()):
        return torch.zeros_like(data)
    pos = torch.arange(data.numel(), device=data.device, dtype=torch.float32)
    return _linear_interp(pos, pos[voiced], data[voiced])


def extract_f0(
    x: torch.Tensor,
    p_len: int,
    f0_up_key: int,
    f0_method: PitchMethod,
    *,
    is_half: bool,
    window: int,
    sr: int,
) -> tuple[torch.Tensor, torch.Tensor]:
    f0_min, f0_max = 50, 1100
    if f0_method == "crepe":
        import torchcrepe

        f0, pd = torchcrepe.predict(
            x.unsqueeze(0), sr, window, f0_min, f0_max, batch_size=512, device=x.device, return_periodicity=True
        )
        pd = torchcrepe.filter.median(pd, 3)
        f0 = torchcrepe.filter.mean(f0, 3)
        f0[pd < 0.1] = 0
        raw_f0 = f0[0]
    elif f0_method == "rmvpe":
        raw_f0 = _load_f0_model("rmvpe", is_half).infer_from_audio(x, thred=0.03)
    elif f0_method == "fcpe":
        inferred = _load_f0_model("fcpe", is_half).infer(
            x.unsqueeze(0), sr=sr, decoder_mode="local_argmax", threshold=0.006
        )
        if not isinstance(inferred, torch.Tensor):
            raise TypeError("FCPE returned invalid pitch values")
        raw_f0 = inferred.squeeze()
    else:
        raw_f0 = _load_f0_model("swift-f0", is_half).infer_from_audio(x)

    f0 = _resize_and_interpolate(raw_f0, p_len).float() * pow(2, f0_up_key / 12)
    mel_min, mel_max = 1127 * log(1 + f0_min / 700), 1127 * log(1 + f0_max / 700)
    f0_mel = 1127 * torch.log1p(f0 / 700)
    f0_mel = torch.where(f0_mel > 0, (f0_mel - mel_min) * 254 / (mel_max - mel_min) + 1, f0_mel)
    f0_coarse = torch.round(f0_mel.clamp(1, 255)).to(dtype=torch.int32)
    return f0_coarse, f0.float()
