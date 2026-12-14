from collections import OrderedDict
from typing import Literal

from pydantic import BaseModel, ConfigDict
import torch
from torch import Tensor, nn

from api.nn import Activation1d, VocoderResBlock, WeightNormConv1d, WeightNormConvTranspose1d
from api.tts.index_cuda_graph import CudaGraphCache, replay_cuda_graph


class VocoderConfig(BaseModel):
    model_config = ConfigDict(extra="ignore", strict=True)

    resblock: Literal["1"] = "1"
    num_mels: int = 80
    upsample_initial_channel: int = 1_536
    upsample_rates: tuple[int, ...] = (4, 4, 2, 2, 2, 2)
    upsample_kernel_sizes: tuple[int, ...] = (8, 8, 4, 4, 4, 4)
    resblock_kernel_sizes: tuple[int, ...] = (3, 7, 11)
    resblock_dilation_sizes: tuple[tuple[int, ...], ...] = ((1, 3, 5), (1, 3, 5), (1, 3, 5))
    activation: Literal["snakebeta"] = "snakebeta"
    snake_logscale: bool = True
    use_bias_at_final: bool = False
    use_tanh_at_final: bool = False


class Vocoder(nn.Module):
    def __init__(self, config: VocoderConfig | None = None) -> None:
        super().__init__()
        config = VocoderConfig() if config is None else config
        if len(config.upsample_rates) != len(config.upsample_kernel_sizes) or len(config.resblock_kernel_sizes) != len(config.resblock_dilation_sizes):
            raise ValueError("Vocoder upsample or residual config lengths do not match")
        self.num_kernels, self.num_upsamples = len(config.resblock_kernel_sizes), len(config.upsample_rates)
        self.conv_pre = WeightNormConv1d(config.num_mels, config.upsample_initial_channel, 7, padding=3)
        self.ups, self.resblocks = nn.ModuleList(), nn.ModuleList()
        ch = config.upsample_initial_channel
        for rate, k in zip(config.upsample_rates, config.upsample_kernel_sizes, strict=True):
            next_ch = ch // 2
            self.ups.append(nn.ModuleList((WeightNormConvTranspose1d(ch, next_ch, k, rate, (k - rate) // 2),)))
            for rk, dilations in zip(config.resblock_kernel_sizes, config.resblock_dilation_sizes, strict=True):
                self.resblocks.append(VocoderResBlock(next_ch, rk, dilations, WeightNormConv1d, snake=True, logarithmic=config.snake_logscale))
            ch = next_ch
        self.activation_post = Activation1d(ch, config.snake_logscale)
        self.use_bias_at_final, self.use_tanh_at_final = config.use_bias_at_final, config.use_tanh_at_final
        self.conv_post = WeightNormConv1d(ch, 1, 7, padding=3, bias=config.use_bias_at_final)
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
