import torch
from torch import nn
from torch.nn import functional as F

from api.pneuma.inference.models.blocks import RMSNorm

V32_FFN_CHANNELS = 512
V33_FFN_CHANNELS = 1024
V33_LAYER_SCALE_INIT = 0.01
ROPE_BASE = 10000.0
LOCAL_CONV_KERNEL_SIZE = 7


class HeadRMSNorm(nn.Module):
    def __init__(self, n_heads: int, head_channels: int, eps: float = 1e-6) -> None:
        super().__init__()
        self.eps = eps
        self.weight = nn.Parameter(torch.ones(n_heads, head_channels))

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        input_dtype = x.dtype
        x_float = x.float()
        variance = x_float.pow(2).mean(dim=-1, keepdim=True)
        x = x_float * torch.rsqrt(variance + self.eps)
        return (x * self.weight.unsqueeze(0).unsqueeze(2)).to(dtype=input_dtype)


class RotaryEmbedding(nn.Module):
    def __init__(self, head_channels: int, base: float = ROPE_BASE) -> None:
        super().__init__()
        if head_channels % 2 != 0:
            raise ValueError("RoPE requires an even head dimension.")
        inv_freq = 1.0 / (
            base
            ** (torch.arange(0, head_channels, 2, dtype=torch.float32) / head_channels)
        )
        self.register_buffer("inv_freq", inv_freq, persistent=False)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        positions = torch.arange(x.shape[-2], device=x.device, dtype=torch.float32)
        inv_freq = self._buffers["inv_freq"]
        if inv_freq is None:
            raise RuntimeError("Rotary frequencies are unavailable")
        inv_freq = inv_freq.to(device=x.device)
        angles = torch.outer(positions, inv_freq)
        cos = angles.cos().to(dtype=x.dtype).unsqueeze(0).unsqueeze(0)
        sin = angles.sin().to(dtype=x.dtype).unsqueeze(0).unsqueeze(0)
        x_even = x[..., 0::2]
        x_odd = x[..., 1::2]
        rotated = torch.stack(
            (x_even * cos - x_odd * sin, x_even * sin + x_odd * cos),
            dim=-1,
        )
        return rotated.flatten(-2)


class V3Attention(nn.Module):
    def __init__(self, channels: int, n_heads: int) -> None:
        super().__init__()
        if channels % n_heads != 0:
            raise ValueError("channels must be divisible by n_heads.")
        self.channels = channels
        self.n_heads = n_heads
        self.head_channels = channels // n_heads
        self.conv_q = nn.Conv1d(channels, channels, 1)
        self.conv_k = nn.Conv1d(channels, channels, 1)
        self.conv_v = nn.Conv1d(channels, channels, 1)
        self.conv_o = nn.Conv1d(channels, channels, 1)
        self.q_norm = HeadRMSNorm(n_heads, self.head_channels)
        self.k_norm = HeadRMSNorm(n_heads, self.head_channels)
        self.rope = RotaryEmbedding(self.head_channels)
        nn.init.xavier_uniform_(self.conv_q.weight)
        nn.init.xavier_uniform_(self.conv_k.weight)
        nn.init.xavier_uniform_(self.conv_v.weight)

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        batch_size, _channels, frame_count = x.shape
        q = self._project(self.conv_q(x))
        k = self._project(self.conv_k(x))
        v = self._project(self.conv_v(x))
        q = self.rope(self.q_norm(q))
        k = self.rope(self.k_norm(k))
        valid_key_mask = x_mask.squeeze(1).to(dtype=torch.bool)[:, None, None, :]
        output = F.scaled_dot_product_attention(
            q,
            k,
            v,
            attn_mask=valid_key_mask,
            dropout_p=0.0,
            is_causal=False,
        )
        output = (
            output.transpose(2, 3)
            .contiguous()
            .view(batch_size, self.channels, frame_count)
        )
        return self.conv_o(output) * x_mask

    def _project(self, x: torch.Tensor) -> torch.Tensor:
        batch_size, _channels, frame_count = x.shape
        return x.view(
            batch_size,
            self.n_heads,
            self.head_channels,
            frame_count,
        ).transpose(2, 3)


class V3SwiGLUFFN(nn.Module):
    def __init__(
        self,
        channels: int,
        kernel_size: int,
        ffn_channels: int = V32_FFN_CHANNELS,
    ) -> None:
        super().__init__()
        self.kernel_size = kernel_size
        self.conv_gate = nn.Conv1d(channels, ffn_channels, kernel_size)
        self.conv_up = nn.Conv1d(channels, ffn_channels, kernel_size)
        self.conv_down = nn.Conv1d(ffn_channels, channels, kernel_size)

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        padded = self._same_padding(x * x_mask)
        x = F.silu(self.conv_gate(padded)) * self.conv_up(padded)
        x = self.conv_down(self._same_padding(x))
        return x * x_mask

    def _same_padding(self, x: torch.Tensor) -> torch.Tensor:
        if self.kernel_size == 1:
            return x
        pad_left = (self.kernel_size - 1) // 2
        pad_right = self.kernel_size // 2
        return F.pad(x, (pad_left, pad_right))


class V3LocalConvBranch(nn.Module):
    def __init__(
        self,
        channels: int,
        kernel_size: int = LOCAL_CONV_KERNEL_SIZE,
        *,
        expanded: bool = False,
        layer_scale_init: float = 1e-4,
    ) -> None:
        super().__init__()
        if kernel_size % 2 != 1:
            raise ValueError("Local depthwise conv kernel size must be odd.")
        self.expanded = expanded
        self.norm = RMSNorm(channels)
        self.depthwise = nn.Conv1d(
            channels,
            channels,
            kernel_size,
            padding=kernel_size // 2,
            groups=channels,
        )
        if expanded:
            self.pointwise_up = nn.Conv1d(channels, channels * 4, 1)
            self.pointwise_down = nn.Conv1d(channels * 4, channels, 1)
        else:
            self.pointwise = nn.Conv1d(channels, channels, 1)
        self.layer_scale = nn.Parameter(torch.full((channels, 1), layer_scale_init))

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        y = self.norm(x)
        y = self.depthwise(y * x_mask)
        if self.expanded:
            y = self.pointwise_down(F.gelu(self.pointwise_up(y)))
        else:
            y = self.pointwise(F.silu(y))
        return y * self.layer_scale.unsqueeze(0) * x_mask


class V3EncoderLayer(nn.Module):
    def __init__(
        self,
        channels: int,
        n_heads: int,
        kernel_size: int,
        *,
        ffn_channels: int = V32_FFN_CHANNELS,
        expanded_local: bool = False,
        layer_scale_init: float = 1e-4,
        use_residual_scale: bool = False,
    ) -> None:
        super().__init__()
        self.use_residual_scale = use_residual_scale
        self.attn_norm = RMSNorm(channels)
        self.attn = V3Attention(channels, n_heads)
        if use_residual_scale:
            self.attn_scale = nn.Parameter(
                torch.full((channels, 1), layer_scale_init)
            )
        self.local = V3LocalConvBranch(
            channels,
            expanded=expanded_local,
            layer_scale_init=layer_scale_init,
        )
        self.ffn_norm = RMSNorm(channels)
        self.ffn = V3SwiGLUFFN(channels, kernel_size, ffn_channels=ffn_channels)
        if use_residual_scale:
            self.ffn_scale = nn.Parameter(
                torch.full((channels, 1), layer_scale_init)
            )

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        attn_out = self.attn(self.attn_norm(x), x_mask)
        if self.use_residual_scale:
            attn_out = self.attn_scale.unsqueeze(0) * attn_out
        x = x + attn_out
        x = x + self.local(x, x_mask)
        ffn_out = self.ffn(self.ffn_norm(x), x_mask)
        if self.use_residual_scale:
            ffn_out = self.ffn_scale.unsqueeze(0) * ffn_out
        x = x + ffn_out
        return x * x_mask


class V3Encoder(nn.Module):
    def __init__(
        self,
        hidden_channels: int,
        n_heads: int,
        n_layers: int,
        kernel_size: int,
        *,
        ffn_channels: int = V32_FFN_CHANNELS,
        expanded_local: bool = False,
        layer_scale_init: float = 1e-4,
        use_residual_scale: bool = False,
    ) -> None:
        super().__init__()
        self.layers = nn.ModuleList(
            [
                V3EncoderLayer(
                    hidden_channels,
                    n_heads,
                    kernel_size,
                    ffn_channels=ffn_channels,
                    expanded_local=expanded_local,
                    layer_scale_init=layer_scale_init,
                    use_residual_scale=use_residual_scale,
                )
                for _ in range(n_layers)
            ]
        )

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        x = x * x_mask
        for layer in self.layers:
            x = layer(x, x_mask)
        return x * x_mask
