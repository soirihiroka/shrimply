from collections.abc import Callable, Sequence
import math

import torch
from torch import Tensor, nn
from torch.nn import functional as F
from torch.nn.utils.parametrize import remove_parametrizations


def load_checkpoint[M: nn.Module](
    factory: Callable[[], M], state: dict[str, Tensor], device: torch.device, dtype: torch.dtype,
) -> M:
    """Load a complete inference checkpoint without first allocating random weights.

    Create nonpersistent buffers on a real device or register them as None until loaded.
    """
    with torch.device("meta"):
        module = factory()
    module.load_state_dict(state, assign=True)
    return module.to(device=device, dtype=dtype).eval()


def remove_weight_norm(module: nn.Module, name: str = "weight") -> nn.Module:
    remove_parametrizations(module, name, leave_parametrized=True)
    return module


def get_padding(kernel_size: int, dilation: int = 1) -> int:
    return (kernel_size * dilation - dilation) // 2


def sequence_mask(lengths: Tensor, max_length: int | None = None) -> Tensor:
    return torch.arange(int(lengths.max().item()) if max_length is None else max_length, dtype=lengths.dtype, device=lengths.device)[None] < lengths[:, None]


def sinusoidal_freqs(dim: int, base: float = 10_000.0) -> Tensor:
    return 1.0 / (base ** (torch.arange(0, dim, 2, dtype=torch.float32) / dim))


def rms_norm(x: Tensor, weight: Tensor, eps: float = 1e-6, *, cast_after: bool = False) -> Tensor:
    xf = x.float()
    normed = xf * torch.rsqrt(xf.square().mean(dim=-1, keepdim=True) + eps)
    return (normed * weight).to(x.dtype) if cast_after else normed.to(x.dtype) * weight


def wavenet_residual(
    x: Tensor, mask: Tensor, in_layers: nn.ModuleList, res_skip_layers: nn.ModuleList,
    cond_all: Tensor | None, hidden: int, drop: nn.Module | None = None,
) -> Tensor:
    out, last = torch.zeros_like(x), len(in_layers) - 1
    for i, (in_layer, res_skip) in enumerate(zip(in_layers, res_skip_layers, strict=True)):
        x_in = in_layer(x) + (cond_all[:, i * 2 * hidden : (i + 1) * 2 * hidden, :] if cond_all is not None else 0)
        acts = torch.tanh(x_in[:, :hidden, :]) * torch.sigmoid(x_in[:, hidden:, :])
        rs = res_skip(drop(acts) if drop is not None else acts)
        if i < last:
            x, out = (x + rs[:, :hidden, :]) * mask, out + rs[:, hidden:, :]
        else:
            out = out + rs
    return out * mask


class WeightNormLayer(nn.Module):
    weight_v: nn.Parameter
    weight_g: nn.Parameter
    bias: nn.Parameter | None

    def _init_weight_norm(self, shape: tuple[int, ...], norm_dims: tuple[int, ...], out_f: int, fan_in: int, bias: bool) -> None:
        weight = nn.init.kaiming_uniform_(torch.empty(shape), a=math.sqrt(5))
        self.weight_v = nn.Parameter(weight)
        self.weight_g = nn.Parameter(torch.linalg.vector_norm(weight, dim=norm_dims, keepdim=True))
        if bias:
            bound = 1 / math.sqrt(fan_in)
            self.bias = nn.Parameter(nn.init.uniform_(torch.empty(out_f), -bound, bound))
        else:
            self.register_parameter("bias", None)
        self._norm_dims = norm_dims

    def _weight(self) -> Tensor:
        return self.weight_v * self.weight_g / torch.linalg.vector_norm(self.weight_v, dim=self._norm_dims, keepdim=True)


class WeightNormLinear(WeightNormLayer):
    def __init__(self, in_dim: int, out_dim: int) -> None:
        super().__init__()
        self._init_weight_norm((out_dim, in_dim), (1,), out_dim, in_dim, True)

    def forward(self, inputs: Tensor) -> Tensor:
        return F.linear(inputs, self._weight(), self.bias)


class WeightNormConv1d(WeightNormLayer):
    def __init__(self, in_ch: int, out_ch: int, kernel_size: int = 1, padding: int = 0, dilation: int = 1, bias: bool = True) -> None:
        super().__init__()
        self._init_weight_norm((out_ch, in_ch, kernel_size), (1, 2), out_ch, in_ch * kernel_size, bias)
        self._padding, self._dilation = padding, dilation

    def forward(self, inputs: Tensor) -> Tensor:
        return F.conv1d(inputs, self._weight(), self.bias, padding=self._padding, dilation=self._dilation)


class WeightNormConvTranspose1d(WeightNormLayer):
    def __init__(self, in_ch: int, out_ch: int, kernel_size: int, stride: int, padding: int) -> None:
        super().__init__()
        self._init_weight_norm((in_ch, out_ch, kernel_size), (1, 2), out_ch, in_ch * kernel_size, True)
        self._stride, self._padding = stride, padding

    def forward(self, inputs: Tensor) -> Tensor:
        return F.conv_transpose1d(inputs, self._weight(), self.bias, stride=self._stride, padding=self._padding)


def kaiser_sinc_filter1d(cutoff: float, half_width: float, kernel_size: int) -> Tensor:
    half = kernel_size // 2
    atten = 2.285 * (half - 1) * math.pi * 4 * half_width + 7.95
    beta = 0.1102 * (atten - 8.7) if atten > 50.0 else (0.5842 * (atten - 21) ** 0.4 + 0.07886 * (atten - 21.0) if atten >= 21.0 else 0.0)
    time = torch.arange(-half, half) + 0.5 if kernel_size % 2 == 0 else torch.arange(kernel_size) - half
    filt = torch.zeros_like(time) if cutoff == 0 else (f := 2 * cutoff * torch.kaiser_window(kernel_size, beta=beta, periodic=False) * torch.sinc(2 * cutoff * time)) / f.sum()
    return filt.view(1, 1, kernel_size)


class UpSample1d(nn.Module):
    filter: Tensor

    def __init__(self, ratio: int = 2, kernel_size: int = 12) -> None:
        super().__init__()
        self.ratio = self.stride = ratio
        self.kernel_size, self.pad = kernel_size, kernel_size // ratio - 1
        self.pad_left, self.pad_right = self.pad * ratio + (kernel_size - ratio) // 2, self.pad * ratio + (kernel_size - ratio + 1) // 2
        self.register_buffer("filter", kaiser_sinc_filter1d(0.5 / ratio, 0.6 / ratio, kernel_size))

    def forward(self, x: Tensor) -> Tensor:
        ch = x.shape[1]
        return (self.ratio * F.conv_transpose1d(F.pad(x, (self.pad, self.pad), mode="replicate"), self.filter.expand(ch, -1, -1), stride=self.stride, groups=ch))[..., self.pad_left : -self.pad_right]


class LowPassFilter1d(nn.Module):
    filter: Tensor

    def __init__(self, ratio: int = 2, kernel_size: int = 12) -> None:
        super().__init__()
        self.pad_left, self.pad_right, self.stride = kernel_size // 2 - int(kernel_size % 2 == 0), kernel_size // 2, ratio
        self.register_buffer("filter", kaiser_sinc_filter1d(0.5 / ratio, 0.6 / ratio, kernel_size))

    def forward(self, x: Tensor) -> Tensor:
        ch = x.shape[1]
        return F.conv1d(F.pad(x, (self.pad_left, self.pad_right), mode="replicate"), self.filter.expand(ch, -1, -1), stride=self.stride, groups=ch)


class DownSample1d(nn.Module):
    def __init__(self, ratio: int = 2, kernel_size: int = 12) -> None:
        super().__init__()
        self.ratio, self.kernel_size, self.lowpass = ratio, kernel_size, LowPassFilter1d(ratio, kernel_size)

    def forward(self, x: Tensor) -> Tensor:
        return self.lowpass(x)


class SnakeBeta(nn.Module):
    def __init__(self, channels: int, alpha_logscale: bool = True) -> None:
        super().__init__()
        initial = torch.zeros(channels) if alpha_logscale else torch.ones(channels)
        self.alpha, self.beta = nn.Parameter(initial.clone()), nn.Parameter(initial)
        self.alpha_logscale = alpha_logscale

    def forward(self, x: Tensor) -> Tensor:
        a, b = self.alpha[None, :, None], self.beta[None, :, None]
        if self.alpha_logscale:
            a, b = torch.exp(a), torch.exp(b)
        return x + torch.sin(x * a).square() / (b + 1e-9)


class Activation1d(nn.Module):
    def __init__(self, channels: int, alpha_logscale: bool = True, up_ratio: int = 2, down_ratio: int = 2, up_kernel_size: int = 12, down_kernel_size: int = 12) -> None:
        super().__init__()
        self.up_ratio, self.down_ratio = up_ratio, down_ratio
        self.act, self.upsample, self.downsample = SnakeBeta(channels, alpha_logscale), UpSample1d(up_ratio, up_kernel_size), DownSample1d(down_ratio, down_kernel_size)

    def forward(self, x: Tensor) -> Tensor:
        return self.downsample(self.act(self.upsample(x)))


class VocoderResBlock(nn.Module):
    def __init__(
        self, channels: int, kernel_size: int, dilation: Sequence[int],
        conv_fn: Callable[[int, int, int, int, int], nn.Module],
        *, snake: bool = True, logarithmic: bool = True, lrelu_slope: float = 0.1,
    ) -> None:
        super().__init__()
        self.convs1 = nn.ModuleList(conv_fn(channels, channels, kernel_size, get_padding(kernel_size, d), d) for d in dilation)
        self.convs2 = nn.ModuleList(conv_fn(channels, channels, kernel_size, get_padding(kernel_size), 1) for _ in dilation)
        self._snake, self._lrelu_slope = snake, lrelu_slope
        if snake:
            self.activations = nn.ModuleList(Activation1d(channels, logarithmic) for _ in range(2 * len(dilation)))

    def forward(self, x: Tensor) -> Tensor:
        for i, (c1, c2) in enumerate(zip(self.convs1, self.convs2, strict=True)):
            if self._snake:
                x = x + c2(self.activations[2 * i + 1](c1(self.activations[2 * i](x))))
            else:
                x = x + c2(F.leaky_relu(c1(F.leaky_relu(x, self._lrelu_slope)), self._lrelu_slope))
        return x

    def remove_weight_norm(self) -> None:
        for layer in (*self.convs1, *self.convs2):
            remove_weight_norm(layer)
