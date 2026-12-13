from collections import OrderedDict
from dataclasses import dataclass

import torch
from torch import Tensor, nn

from api.nn import Activation1d, WeightNormConv1d, WeightNormConvTranspose1d, get_padding
from api.tts.index_cuda_graph import CudaGraphCache, replay_cuda_graph


@dataclass(frozen=True, slots=True)
class VocoderConfig:
    mel_channels: int = 80
    initial_channels: int = 1_536
    upsample_rates: tuple[int, ...] = (4, 4, 2, 2, 2, 2)
    upsample_kernel_sizes: tuple[int, ...] = (8, 8, 4, 4, 4, 4)
    residual_kernel_sizes: tuple[int, ...] = (3, 7, 11)
    residual_dilations: tuple[tuple[int, ...], ...] = ((1, 3, 5), (1, 3, 5), (1, 3, 5))
    snake_logscale: bool = True
    use_final_tanh: bool = False
    final_bias: bool = False

    def validate(self) -> None:
        if len(self.upsample_rates) != len(self.upsample_kernel_sizes):
            raise ValueError("Vocoder upsample rates and kernels must have equal lengths")
        if len(self.residual_kernel_sizes) != len(self.residual_dilations):
            raise ValueError("Vocoder residual kernels and dilations must have equal lengths")


class AMPBlock1(nn.Module):
    def __init__(self, channels: int, kernel_size: int, dilations: tuple[int, ...], logarithmic: bool) -> None:
        super().__init__()
        self.convs1 = nn.ModuleList(
            WeightNormConv1d(channels, channels, kernel_size, get_padding(kernel_size, d), d)
            for d in dilations
        )
        self.convs2 = nn.ModuleList(
            WeightNormConv1d(channels, channels, kernel_size, get_padding(kernel_size))
            for _ in dilations
        )
        self.activations = nn.ModuleList(Activation1d(channels, logarithmic) for _ in range(2 * len(dilations)))

    def forward(self, values: Tensor) -> Tensor:
        for i, (c1, c2) in enumerate(zip(self.convs1, self.convs2, strict=True)):
            values = values + c2(self.activations[2 * i + 1](c1(self.activations[2 * i](values))))
        return values


class Vocoder(nn.Module):
    def __init__(self, config: VocoderConfig = VocoderConfig()) -> None:
        super().__init__()
        config.validate()
        self.num_kernels = len(config.residual_kernel_sizes)
        self.num_upsamples = len(config.upsample_rates)
        self.conv_pre = WeightNormConv1d(config.mel_channels, config.initial_channels, 7, padding=3)
        self.ups = nn.ModuleList()
        self.resblocks = nn.ModuleList()
        ch = config.initial_channels
        for rate, k in zip(config.upsample_rates, config.upsample_kernel_sizes, strict=True):
            next_ch = ch // 2
            self.ups.append(nn.ModuleList((WeightNormConvTranspose1d(ch, next_ch, k, rate, (k - rate) // 2),)))
            for rk, dilations in zip(config.residual_kernel_sizes, config.residual_dilations, strict=True):
                self.resblocks.append(AMPBlock1(next_ch, rk, dilations, config.snake_logscale))
            ch = next_ch
        self.activation_post = Activation1d(ch, config.snake_logscale)
        self.use_bias_at_final = config.final_bias
        self.conv_post = WeightNormConv1d(ch, 1, 7, padding=3, bias=config.final_bias)
        self.use_tanh_at_final = config.use_final_tanh
        self.use_cuda_graph = False
        self._cuda_graphs: CudaGraphCache = OrderedDict()

    def forward(self, mel: Tensor) -> Tensor:
        if self.use_cuda_graph:
            return replay_cuda_graph(self._cuda_graphs, self._render, (mel,)).clone()
        return self._render(mel)

    def _render(self, mel: Tensor) -> Tensor:
        x = self.conv_pre(mel)
        for i, upsamplers in enumerate(self.ups):
            if not isinstance(upsamplers, nn.ModuleList):
                raise TypeError("Vocoder has an invalid upsampling stage")
            x = upsamplers[0](x)
            blocks = self.resblocks[i * self.num_kernels : (i + 1) * self.num_kernels]
            x = sum((block(x) for block in blocks[1:]), blocks[0](x)) / self.num_kernels
        x = self.conv_post(self.activation_post(x))
        return torch.tanh(x) if self.use_tanh_at_final else x.clamp(-1, 1)
