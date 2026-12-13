import math

import torch
from torch import Tensor, nn
from torch.nn import functional as F
from torch.nn.utils.parametrize import remove_parametrizations


def remove_weight_norm(module: nn.Module, name: str = "weight") -> nn.Module:
    remove_parametrizations(module, name, leave_parametrized=True)
    return module


def init_weights(m: nn.Module, mean: float = 0.0, std: float = 0.01) -> None:
    if isinstance(m, (nn.Conv1d, nn.ConvTranspose1d)):
        m.weight.data.normal_(mean, std)


def get_padding(kernel_size: int, dilation: int = 1) -> int:
    return (kernel_size * dilation - dilation) // 2


def sequence_mask(lengths: Tensor, max_length: int | None = None) -> Tensor:
    if max_length is None:
        max_length = int(lengths.max().item())
    return torch.arange(max_length, dtype=lengths.dtype, device=lengths.device).unsqueeze(
        0
    ) < lengths.unsqueeze(1)


class WeightNormLayer(nn.Module):
    weight_v: nn.Parameter
    weight_g: nn.Parameter
    bias: nn.Parameter | None
    weight_precomputed: bool

    def _init_weight_norm(
        self,
        weight_shape: tuple[int, ...],
        norm_dims: tuple[int, ...],
        out_features: int,
        fan_in: int,
        bias: bool,
    ) -> None:
        weight = torch.empty(weight_shape)
        nn.init.kaiming_uniform_(weight, a=math.sqrt(5))
        self.weight_v = nn.Parameter(weight)
        self.weight_g = nn.Parameter(
            torch.linalg.vector_norm(weight, dim=norm_dims, keepdim=True)
        )
        if bias:
            self.bias = nn.Parameter(torch.empty(out_features))
            bound = 1 / math.sqrt(fan_in)
            nn.init.uniform_(self.bias, -bound, bound)
        else:
            self.register_parameter("bias", None)
        self._norm_dims = norm_dims
        self.weight_precomputed = False

    def _weight(self) -> Tensor:
        if self.weight_precomputed:
            return self.weight_v
        norm = torch.linalg.vector_norm(
            self.weight_v, dim=self._norm_dims, keepdim=True
        )
        return self.weight_v * self.weight_g / norm


class WeightNormLinear(WeightNormLayer):
    def __init__(self, input_dimension: int, output_dimension: int) -> None:
        super().__init__()
        self._init_weight_norm(
            (output_dimension, input_dimension),
            (1,),
            output_dimension,
            input_dimension,
            bias=True,
        )

    def forward(self, inputs: Tensor) -> Tensor:
        return F.linear(inputs, self._weight(), self.bias)


class WeightNormConv1d(WeightNormLayer):
    def __init__(
        self,
        input_channels: int,
        output_channels: int,
        kernel_size: int = 1,
        padding: int = 0,
        dilation: int = 1,
        bias: bool = True,
    ) -> None:
        super().__init__()
        self._init_weight_norm(
            (output_channels, input_channels, kernel_size),
            (1, 2),
            output_channels,
            input_channels * kernel_size,
            bias=bias,
        )
        self._padding = padding
        self._dilation = dilation

    def forward(self, inputs: Tensor) -> Tensor:
        return F.conv1d(
            inputs,
            self._weight(),
            self.bias,
            padding=self._padding,
            dilation=self._dilation,
        )


class WeightNormConvTranspose1d(WeightNormLayer):
    def __init__(
        self,
        input_channels: int,
        output_channels: int,
        kernel_size: int,
        stride: int,
        padding: int,
    ) -> None:
        super().__init__()
        self._init_weight_norm(
            (input_channels, output_channels, kernel_size),
            (1, 2),
            output_channels,
            input_channels * kernel_size,
            bias=True,
        )
        self._stride = stride
        self._padding = padding

    def forward(self, inputs: Tensor) -> Tensor:
        return F.conv_transpose1d(
            inputs,
            self._weight(),
            self.bias,
            stride=self._stride,
            padding=self._padding,
        )


def kaiser_sinc_filter1d(
    cutoff: float, half_width: float, kernel_size: int
) -> Tensor:
    half_size = kernel_size // 2
    attenuation = 2.285 * (half_size - 1) * math.pi * 4 * half_width + 7.95
    if attenuation > 50.0:
        beta = 0.1102 * (attenuation - 8.7)
    elif attenuation >= 21.0:
        beta = 0.5842 * (attenuation - 21) ** 0.4 + 0.07886 * (attenuation - 21.0)
    else:
        beta = 0.0
    window = torch.kaiser_window(kernel_size, beta=beta, periodic=False)
    time = (
        torch.arange(-half_size, half_size) + 0.5
        if kernel_size % 2 == 0
        else torch.arange(kernel_size) - half_size
    )
    if cutoff == 0:
        filt = torch.zeros_like(time)
    else:
        filt = 2 * cutoff * window * torch.sinc(2 * cutoff * time)
        filt = filt / filt.sum()
    return filt.view(1, 1, kernel_size)


class UpSample1d(nn.Module):
    filter: Tensor

    def __init__(self, ratio: int = 2, kernel_size: int = 12) -> None:
        super().__init__()
        self.ratio = ratio
        self.kernel_size = kernel_size
        self.stride = ratio
        self.pad = kernel_size // ratio - 1
        self.pad_left = self.pad * ratio + (kernel_size - ratio) // 2
        self.pad_right = self.pad * ratio + (kernel_size - ratio + 1) // 2
        self.register_buffer(
            "filter", kaiser_sinc_filter1d(0.5 / ratio, 0.6 / ratio, kernel_size)
        )

    def forward(self, values: Tensor) -> Tensor:
        channels = values.shape[1]
        values = F.pad(values, (self.pad, self.pad), mode="replicate")
        values = self.ratio * F.conv_transpose1d(
            values,
            self.filter.expand(channels, -1, -1),
            stride=self.stride,
            groups=channels,
        )
        return values[..., self.pad_left : -self.pad_right]


class LowPassFilter1d(nn.Module):
    filter: Tensor

    def __init__(self, ratio: int = 2, kernel_size: int = 12) -> None:
        super().__init__()
        self.pad_left = kernel_size // 2 - int(kernel_size % 2 == 0)
        self.pad_right = kernel_size // 2
        self.stride = ratio
        self.register_buffer(
            "filter", kaiser_sinc_filter1d(0.5 / ratio, 0.6 / ratio, kernel_size)
        )

    def forward(self, values: Tensor) -> Tensor:
        channels = values.shape[1]
        values = F.pad(values, (self.pad_left, self.pad_right), mode="replicate")
        return F.conv1d(
            values,
            self.filter.expand(channels, -1, -1),
            stride=self.stride,
            groups=channels,
        )


class DownSample1d(nn.Module):
    def __init__(self, ratio: int = 2, kernel_size: int = 12) -> None:
        super().__init__()
        self.ratio = ratio
        self.kernel_size = kernel_size
        self.lowpass = LowPassFilter1d(ratio, kernel_size)

    def forward(self, values: Tensor) -> Tensor:
        return self.lowpass(values)


class SnakeBeta(nn.Module):
    def __init__(self, channels: int, alpha_logscale: bool = True) -> None:
        super().__init__()
        initial = torch.zeros(channels) if alpha_logscale else torch.ones(channels)
        self.alpha = nn.Parameter(initial.clone())
        self.beta = nn.Parameter(initial)
        self.alpha_logscale = alpha_logscale
        self.use_triton = False

    def forward(self, values: Tensor) -> Tensor:
        if self.use_triton:
            from api.tts.index_triton import snake_beta

            return snake_beta(values, self.alpha, self.beta, self.alpha_logscale)
        alpha = self.alpha[None, :, None]
        beta = self.beta[None, :, None]
        if self.alpha_logscale:
            alpha = torch.exp(alpha)
            beta = torch.exp(beta)
        return values + torch.sin(values * alpha).square() / (beta + 1e-9)


class Activation1d(nn.Module):
    def __init__(
        self,
        channels: int,
        alpha_logscale: bool = True,
        up_ratio: int = 2,
        down_ratio: int = 2,
        up_kernel_size: int = 12,
        down_kernel_size: int = 12,
    ) -> None:
        super().__init__()
        self.up_ratio = up_ratio
        self.down_ratio = down_ratio
        self.act = SnakeBeta(channels, alpha_logscale)
        self.upsample = UpSample1d(up_ratio, up_kernel_size)
        self.downsample = DownSample1d(down_ratio, down_kernel_size)

    def forward(self, values: Tensor) -> Tensor:
        return self.downsample(self.act(self.upsample(values)))
