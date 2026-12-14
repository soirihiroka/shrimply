from collections.abc import Sequence
import math

import numpy as np
import torch
from torch import nn
from torch.nn import Conv1d, ConvTranspose1d, functional as F
from torch.nn.utils.parametrizations import weight_norm

from api.nn import Activation1d, VocoderResBlock, remove_weight_norm

LRELU_SLOPE = 0.1


class SineGen(nn.Module):
    def __init__(self, samp_rate: int, harmonic_num: int = 0) -> None:
        super().__init__()
        self.sine_amp, self.noise_std, self.dim, self.sampling_rate = 0.1, 0.003, harmonic_num + 1, samp_rate

    def forward(self, f0: torch.Tensor, upp: int) -> torch.Tensor:
        with torch.no_grad():
            f0 = f0.unsqueeze(-1)
            rad = f0 / self.sampling_rate * torch.arange(1, upp + 1, dtype=f0.dtype, device=f0.device)
            rad_acc = (torch.fmod(rad[:, :-1, -1:].float() + 0.5, 1.0) - 0.5).cumsum(dim=1).fmod(1.0).to(f0)
            rad = (rad + F.pad(rad_acc, (0, 0, 1, 0))).reshape(f0.shape[0], -1, 1)
            rad = rad * torch.arange(1, self.dim + 1, dtype=f0.dtype, device=f0.device).reshape(1, 1, -1)
            rand_ini = torch.rand(1, 1, self.dim, device=f0.device)
            rand_ini[..., 0] = 0
            sines = torch.sin(2 * np.pi * (rad + rand_ini)) * self.sine_amp
            uv = F.interpolate((f0 > 0.0).to(f0.dtype).transpose(2, 1), scale_factor=float(upp), mode="nearest").transpose(2, 1)
            return sines * uv + (uv * self.noise_std + (1 - uv) * self.sine_amp / 3) * torch.randn_like(sines)


class SourceModuleHnNSF(nn.Module):
    def __init__(self, sampling_rate: int) -> None:
        super().__init__()
        self.l_sin_gen = SineGen(sampling_rate)
        self.l_linear = nn.Linear(1, 1)
        self.l_tanh = nn.Tanh()

    def forward(self, x: torch.Tensor, upp: int = 1) -> torch.Tensor:
        return self.l_tanh(self.l_linear(self.l_sin_gen(x, upp).to(dtype=self.l_linear.weight.dtype)))


def _wn_conv1d(in_ch: int, out_ch: int, k: int, pad: int, dil: int) -> nn.Module:
    return weight_norm(Conv1d(in_ch, out_ch, k, 1, padding=pad, dilation=dil))


class NSFGenerator(nn.Module):
    """Unified HiFi-GAN NSF (v2) and BigVGAN-NSF (v3/v3.2/v3.3) generator."""

    def __init__(
        self, initial_channel: int, resblock_kernel_sizes: Sequence[int],
        resblock_dilation_sizes: Sequence[Sequence[int]], upsample_rates: Sequence[int],
        upsample_initial_channel: int, upsample_kernel_sizes: Sequence[int],
        *, sr: int, bigvgan: bool, gin_channels: int = 0,
    ) -> None:
        super().__init__()
        self.bigvgan, self.num_kernels, self.upp = bigvgan, len(resblock_kernel_sizes), math.prod(upsample_rates)
        if not bigvgan:
            self.f0_upsamp = nn.Upsample(scale_factor=self.upp)
        self.m_source = SourceModuleHnNSF(sr)
        conv_pre = Conv1d(initial_channel, upsample_initial_channel, 7, 1, padding=3)
        self.conv_pre: nn.Module = weight_norm(conv_pre) if bigvgan else conv_pre
        self.noise_convs, self.ups, self.resblocks = nn.ModuleList(), nn.ModuleList(), nn.ModuleList()
        ch = upsample_initial_channel
        for i, (u, k) in enumerate(zip(upsample_rates, upsample_kernel_sizes)):
            in_ch, ch = upsample_initial_channel // (2**i), upsample_initial_channel // (2 ** (i + 1))
            self.ups.append(weight_norm(ConvTranspose1d(in_ch, ch, k, u, padding=(k - u) // 2)))
            if i + 1 < len(upsample_rates):
                stride_f0 = math.prod(upsample_rates[i + 1 :])
                self.noise_convs.append(Conv1d(1, ch, kernel_size=stride_f0 * 2, stride=stride_f0, padding=stride_f0 // 2))
            else:
                self.noise_convs.append(Conv1d(1, ch, kernel_size=1))
            for k_res, dil in zip(resblock_kernel_sizes, resblock_dilation_sizes):
                self.resblocks.append(VocoderResBlock(ch, k_res, dil, _wn_conv1d, snake=bigvgan, lrelu_slope=LRELU_SLOPE))
        if bigvgan:
            self.activation_post = Activation1d(ch)
        conv_post = Conv1d(ch, 1, 7, 1, padding=3, bias=False)
        self.conv_post: nn.Module = weight_norm(conv_post) if bigvgan else conv_post
        if gin_channels:
            self.cond = Conv1d(gin_channels, upsample_initial_channel, 1)

    def forward(self, x: torch.Tensor, f0: torch.Tensor, g: torch.Tensor | None = None) -> torch.Tensor:
        har_source = self.m_source(f0, self.upp).transpose(1, 2)
        x = self.conv_pre(x)
        if g is not None:
            x = x + self.cond(g)
        for i, (upsample, noise_conv) in enumerate(zip(self.ups, self.noise_convs)):
            if not self.bigvgan:
                x = F.leaky_relu(x, LRELU_SLOPE)
            x = upsample(x) + noise_conv(har_source)
            blocks = [self.resblocks[i * self.num_kernels + j](x) for j in range(self.num_kernels)]
            x = sum(blocks[1:], blocks[0]) / self.num_kernels
        x = self.conv_post(self.activation_post(x) if self.bigvgan else F.leaky_relu(x))
        return x.clamp(-1.0, 1.0) if self.bigvgan else torch.tanh(x)

    def remove_weight_norm(self) -> None:
        if self.bigvgan:
            remove_weight_norm(self.conv_pre)
            remove_weight_norm(self.conv_post)
        for layer in self.ups:
            remove_weight_norm(layer)
        for block in self.resblocks:
            assert isinstance(block, VocoderResBlock)
            block.remove_weight_norm()
