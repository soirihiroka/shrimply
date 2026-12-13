import math
from collections.abc import Sequence

import numpy as np
import torch
from torch import nn
from torch.nn import Conv1d, ConvTranspose1d
from torch.nn import functional as F
from torch.nn.utils.parametrizations import weight_norm

from api.nn import Activation1d, get_padding, init_weights, remove_weight_norm

LRELU_SLOPE = 0.1


class SineGen(nn.Module):
    def __init__(self, samp_rate: int, harmonic_num: int = 0) -> None:
        super().__init__()
        self.sine_amp, self.noise_std = 0.1, 0.003
        self.dim = harmonic_num + 1
        self.sampling_rate = samp_rate

    def forward(self, f0: torch.Tensor, upp: int) -> torch.Tensor:
        with torch.no_grad():
            f0 = f0.unsqueeze(-1)
            a = torch.arange(1, upp + 1, dtype=f0.dtype, device=f0.device)
            rad = f0 / self.sampling_rate * a
            rad_acc = (torch.fmod(rad[:, :-1, -1:].float() + 0.5, 1.0) - 0.5).cumsum(dim=1).fmod(1.0).to(f0)
            rad = (rad + F.pad(rad_acc, (0, 0, 1, 0))).reshape(f0.shape[0], -1, 1)
            rad = rad * torch.arange(1, self.dim + 1, dtype=f0.dtype, device=f0.device).reshape(1, 1, -1)
            rand_ini = torch.rand(1, 1, self.dim, device=f0.device)
            rand_ini[..., 0] = 0
            sines = torch.sin(2 * np.pi * (rad + rand_ini)) * self.sine_amp
            uv = F.interpolate((f0 > 0.0).to(f0.dtype).transpose(2, 1), scale_factor=float(upp), mode="nearest").transpose(2, 1)
            noise = (uv * self.noise_std + (1 - uv) * self.sine_amp / 3) * torch.randn_like(sines)
            return sines * uv + noise


class SourceModuleHnNSF(nn.Module):
    def __init__(self, sampling_rate: int) -> None:
        super().__init__()
        self.l_sin_gen = SineGen(sampling_rate)
        self.l_linear = nn.Linear(1, 1)
        self.l_tanh = nn.Tanh()

    def forward(self, x: torch.Tensor, upp: int = 1) -> torch.Tensor:
        sines = self.l_sin_gen(x, upp).to(dtype=self.l_linear.weight.dtype)
        return self.l_tanh(self.l_linear(sines))


class ResBlock1(nn.Module):
    def __init__(self, channels: int, kernel_size: int = 3, dilation: Sequence[int] = (1, 3, 5)) -> None:
        super().__init__()
        self.convs1 = nn.ModuleList(
            weight_norm(Conv1d(channels, channels, kernel_size, 1, dilation=d, padding=get_padding(kernel_size, d)))
            for d in dilation
        )
        self.convs2 = nn.ModuleList(
            weight_norm(Conv1d(channels, channels, kernel_size, 1, dilation=1, padding=get_padding(kernel_size, 1)))
            for _ in dilation
        )
        self.convs1.apply(init_weights)
        self.convs2.apply(init_weights)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        for c1, c2 in zip(self.convs1, self.convs2):
            x = x + c2(F.leaky_relu(c1(F.leaky_relu(x, LRELU_SLOPE)), LRELU_SLOPE))
        return x

    def remove_weight_norm(self) -> None:
        for layer in (*self.convs1, *self.convs2):
            remove_weight_norm(layer)


class AMPBlock1(nn.Module):
    def __init__(self, channels: int, kernel_size: int = 3, dilation: Sequence[int] = (1, 3, 5)) -> None:
        super().__init__()
        self.convs1 = nn.ModuleList(
            weight_norm(Conv1d(channels, channels, kernel_size, 1, dilation=d, padding=get_padding(kernel_size, d)))
            for d in dilation
        )
        self.convs2 = nn.ModuleList(
            weight_norm(Conv1d(channels, channels, kernel_size, 1, dilation=1, padding=get_padding(kernel_size, 1)))
            for _ in dilation
        )
        self.convs1.apply(init_weights)
        self.convs2.apply(init_weights)
        self.activations = nn.ModuleList(Activation1d(channels) for _ in range(2 * len(dilation)))

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        for i, (c1, c2) in enumerate(zip(self.convs1, self.convs2)):
            x = x + c2(self.activations[2 * i + 1](c1(self.activations[2 * i](x))))
        return x

    def remove_weight_norm(self) -> None:
        for layer in (*self.convs1, *self.convs2):
            remove_weight_norm(layer)


class NSFGenerator(nn.Module):
    """Unified HiFi-GAN NSF (v2) and BigVGAN-NSF (v3/v3.2/v3.3) generator."""

    def __init__(
        self,
        initial_channel: int,
        resblock_kernel_sizes: Sequence[int],
        resblock_dilation_sizes: Sequence[Sequence[int]],
        upsample_rates: Sequence[int],
        upsample_initial_channel: int,
        upsample_kernel_sizes: Sequence[int],
        *,
        sr: int,
        bigvgan: bool,
        gin_channels: int = 0,
    ) -> None:
        super().__init__()
        self.bigvgan = bigvgan
        self.num_kernels = len(resblock_kernel_sizes)
        self.upp = math.prod(upsample_rates)
        if not bigvgan:
            self.f0_upsamp = nn.Upsample(scale_factor=self.upp)
        self.m_source = SourceModuleHnNSF(sr)
        conv_pre = Conv1d(initial_channel, upsample_initial_channel, 7, 1, padding=3)
        self.conv_pre: nn.Module = weight_norm(conv_pre) if bigvgan else conv_pre
        self.noise_convs = nn.ModuleList()
        self.ups = nn.ModuleList()
        self.resblocks = nn.ModuleList()
        block_cls = AMPBlock1 if bigvgan else ResBlock1
        ch = upsample_initial_channel
        for i, (u, k) in enumerate(zip(upsample_rates, upsample_kernel_sizes)):
            in_ch = upsample_initial_channel // (2**i)
            ch = upsample_initial_channel // (2 ** (i + 1))
            self.ups.append(weight_norm(ConvTranspose1d(in_ch, ch, k, u, padding=(k - u) // 2)))
            if i + 1 < len(upsample_rates):
                stride_f0 = math.prod(upsample_rates[i + 1 :])
                self.noise_convs.append(Conv1d(1, ch, kernel_size=stride_f0 * 2, stride=stride_f0, padding=stride_f0 // 2))
            else:
                self.noise_convs.append(Conv1d(1, ch, kernel_size=1))
            for k_res, dil in zip(resblock_kernel_sizes, resblock_dilation_sizes):
                self.resblocks.append(block_cls(ch, k_res, dil))
        if bigvgan:
            self.activation_post = Activation1d(ch)
        conv_post = Conv1d(ch, 1, 7, 1, padding=3, bias=False)
        self.conv_post: nn.Module = weight_norm(conv_post) if bigvgan else conv_post
        self.ups.apply(init_weights)
        if bigvgan:
            self.conv_post.apply(init_weights)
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
        x = self.activation_post(x) if self.bigvgan else F.leaky_relu(x)
        x = self.conv_post(x)
        return x.clamp(-1.0, 1.0) if self.bigvgan else torch.tanh(x)

    def remove_weight_norm(self) -> None:
        if self.bigvgan:
            remove_weight_norm(self.conv_pre)
            remove_weight_norm(self.conv_post)
        for layer in self.ups:
            remove_weight_norm(layer)
        for block in self.resblocks:
            assert isinstance(block, (ResBlock1, AMPBlock1))
            block.remove_weight_norm()
