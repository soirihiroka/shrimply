from collections.abc import Callable
import math
from typing import Literal

import torch
from torch import nn
from torch.nn import functional as F
from torch.nn.utils.parametrizations import weight_norm

from api.nn import get_padding, rms_norm, sequence_mask, wavenet_residual
from api.pneuma.inference.generators import NSFGenerator
from api.pneuma.inference.runtime import TRAINING_SAMPLE_RATE, VERSION_CONFIGS


def sample_prior(m_p: torch.Tensor, logs_p: torch.Tensor, x_mask: torch.Tensor, noise_scale: float = 0.66666) -> torch.Tensor:
    return (m_p + torch.exp(logs_p) * torch.randn_like(m_p) * noise_scale) * x_mask


class LayerNorm(nn.Module):
    def __init__(self, channels: int, eps: float = 1e-5) -> None:
        super().__init__()
        self.channels, self.eps = channels, eps
        self.gamma, self.beta = nn.Parameter(torch.ones(channels)), nn.Parameter(torch.zeros(channels))

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return F.layer_norm(x.transpose(1, -1), (self.channels,), self.gamma, self.beta, self.eps).transpose(1, -1)


class RMSNorm(nn.Module):
    def __init__(self, channels: int, eps: float = 1e-6) -> None:
        super().__init__()
        self.eps, self.gamma = eps, nn.Parameter(torch.ones(channels))

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return rms_norm(x.transpose(1, -1), self.gamma, self.eps, cast_after=True).transpose(1, -1)


class WaveNetResidualBlock(nn.Module):
    def __init__(self, hidden: int, kernel_size: int, dilation_rate: int, n_layers: int, gin_channels: int = 0) -> None:
        super().__init__()
        self.hidden_channels = hidden
        if gin_channels:
            self.cond_layer = weight_norm(nn.Conv1d(gin_channels, 2 * hidden * n_layers, 1), name="weight")
        self.in_layers = nn.ModuleList(
            weight_norm(nn.Conv1d(hidden, 2 * hidden, kernel_size, dilation=dilation_rate**i, padding=get_padding(kernel_size, dilation_rate**i)), name="weight")
            for i in range(n_layers)
        )
        self.res_skip_layers = nn.ModuleList(
            weight_norm(nn.Conv1d(hidden, 2 * hidden if i < n_layers - 1 else hidden, 1), name="weight")
            for i in range(n_layers)
        )

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor, g: torch.Tensor | None = None) -> torch.Tensor:
        g_proj = self.cond_layer(g) if g is not None else None
        return wavenet_residual(x, x_mask, self.in_layers, self.res_skip_layers, g_proj, self.hidden_channels)


class Flip(nn.Module):
    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return torch.flip(x, [1])


class ResidualCouplingLayer(nn.Module):
    def __init__(self, channels: int, hidden: int, kernel_size: int, dilation_rate: int, n_layers: int, gin_channels: int = 0) -> None:
        super().__init__()
        self.half_channels = channels // 2
        self.pre = nn.Conv1d(self.half_channels, hidden, 1)
        self.enc = WaveNetResidualBlock(hidden, kernel_size, dilation_rate, n_layers, gin_channels=gin_channels)
        self.post = nn.Conv1d(hidden, self.half_channels, 1)

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor, g: torch.Tensor | None = None, reverse: bool = False) -> torch.Tensor:
        x0, x1 = torch.split(x, [self.half_channels] * 2, 1)
        m = self.post(self.enc(self.pre(x0) * x_mask, x_mask, g=g)) * x_mask
        return torch.cat([x0, ((x1 - m) if reverse else (m + x1)) * x_mask], 1)


class ResidualCouplingBlock(nn.Module):
    def __init__(self, layer_fn: Callable[[], nn.Module], n_flows: int = 4, *, mask_output: bool = False) -> None:
        super().__init__()
        self.flows = nn.ModuleList(m for _ in range(n_flows) for m in (layer_fn(), Flip()))
        self._mask_output = mask_output

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor, g: torch.Tensor | None = None, reverse: bool = False) -> torch.Tensor:
        for flow in reversed(self.flows) if reverse else self.flows:
            if isinstance(flow, Flip):
                x = flow(x)
            elif g is not None:
                x = flow(x, x_mask, g=g, reverse=reverse)
            else:
                x = flow(x, x_mask, reverse=reverse)
        return x * x_mask if self._mask_output else x


class MultiHeadAttention(nn.Module):
    def __init__(self, channels: int, n_heads: int, window_size: int = 10) -> None:
        super().__init__()
        self.n_heads, self.window_size, self.k_channels = n_heads, window_size, channels // n_heads
        self.conv_q, self.conv_k, self.conv_v, self.conv_o = (nn.Conv1d(channels, channels, 1) for _ in range(4))
        rel_std = self.k_channels**-0.5
        self.emb_rel_k = nn.Parameter(torch.randn(1, window_size * 2 + 1, self.k_channels) * rel_std)
        self.emb_rel_v = nn.Parameter(torch.randn(1, window_size * 2 + 1, self.k_channels) * rel_std)

    def _rel(self, emb: torch.Tensor, length: int) -> torch.Tensor:
        pad, start = max(length - (self.window_size + 1), 0), max((self.window_size + 1) - length, 0)
        return (F.pad(emb, (0, 0, pad, pad)) if pad > 0 else emb)[:, start : start + 2 * length - 1]

    def forward(self, x: torch.Tensor, attn_mask: torch.Tensor) -> torch.Tensor:
        b, d, t = x.size()
        proj = lambda layer: layer(x).view(b, self.n_heads, self.k_channels, t).transpose(2, 3)
        q, k, v = proj(self.conv_q) / math.sqrt(self.k_channels), proj(self.conv_k), proj(self.conv_v)
        rel_logits = F.pad(torch.matmul(q, self._rel(self.emb_rel_k, t).unsqueeze(0).transpose(-2, -1)), (0, 1)).view(b, self.n_heads, t * 2 * t)
        scores_local = F.pad(rel_logits, (0, t - 1)).view(b, self.n_heads, t + 1, 2 * t - 1)[:, :, :t, t - 1 :]
        p_attn = F.softmax((torch.matmul(q, k.transpose(-2, -1)) + scores_local).masked_fill(attn_mask == 0, -1e4), dim=-1)
        rel_w = F.pad(F.pad(p_attn, (0, t - 1)).view(b, self.n_heads, t * (2 * t - 1)), (t, 0)).view(b, self.n_heads, t, 2 * t)[:, :, :, 1:]
        out = torch.matmul(p_attn, v) + torch.matmul(rel_w, self._rel(self.emb_rel_v, t).unsqueeze(0))
        return self.conv_o(out.transpose(2, 3).contiguous().view(b, d, t))


class FFN(nn.Module):
    def __init__(self, channels: int, filter_channels: int, kernel_size: int) -> None:
        super().__init__()
        self.pad = ((kernel_size - 1) // 2, kernel_size // 2) if kernel_size > 1 else None
        self.conv_1 = nn.Conv1d(channels, filter_channels, kernel_size)
        self.conv_2 = nn.Conv1d(filter_channels, channels, kernel_size)

    def _pad(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        x = x * x_mask
        return F.pad(x, self.pad) if self.pad is not None else x

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        return self.conv_2(self._pad(F.relu(self.conv_1(self._pad(x, x_mask))), x_mask)) * x_mask


class Encoder(nn.Module):
    def __init__(self, hidden: int, filter_channels: int, n_heads: int, n_layers: int, kernel_size: int) -> None:
        super().__init__()
        self.attn_layers = nn.ModuleList(MultiHeadAttention(hidden, n_heads) for _ in range(n_layers))
        self.norm_layers_1 = nn.ModuleList(LayerNorm(hidden) for _ in range(n_layers))
        self.ffn_layers = nn.ModuleList(FFN(hidden, filter_channels, kernel_size) for _ in range(n_layers))
        self.norm_layers_2 = nn.ModuleList(LayerNorm(hidden) for _ in range(n_layers))

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        attn_mask = x_mask.unsqueeze(2) * x_mask.unsqueeze(-1)
        x = x * x_mask
        for attn, n1, ffn, n2 in zip(self.attn_layers, self.norm_layers_1, self.ffn_layers, self.norm_layers_2):
            x = n2((x := n1(x + attn(x, attn_mask))) + ffn(x, x_mask))
        return x * x_mask


class TextEncoder(nn.Module):
    def __init__(self, in_ch: int, out_ch: int, hidden: int, filter_ch: int, n_heads: int, n_layers: int, kernel_size: int) -> None:
        super().__init__()
        self.out_channels, self.hidden_channels = out_ch, hidden
        self.emb_phone = nn.Linear(in_ch, hidden)
        self.lrelu = nn.LeakyReLU(0.1, inplace=True)
        self.emb_pitch = nn.Embedding(256, hidden)
        self.encoder = Encoder(hidden, filter_ch, n_heads, n_layers, kernel_size)
        self.proj = nn.Conv1d(hidden, out_ch * 2, 1)

    def forward(self, phone: torch.Tensor, pitch: torch.Tensor, lengths: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
        x = self.lrelu((self.emb_phone(phone) + self.emb_pitch(pitch)) * math.sqrt(self.hidden_channels)).transpose(1, -1)
        x_mask = sequence_mask(lengths, x.size(2)).unsqueeze(1).to(x.dtype)
        m, logs = torch.split(self.proj(self.encoder(x * x_mask, x_mask)) * x_mask, self.out_channels, dim=1)
        return m, logs, x_mask


class SpeakerConditionedSynthesizer(nn.Module):
    def __init__(self, version: Literal["v2", "v3"]) -> None:
        super().__init__()
        m = VERSION_CONFIGS[version]
        assert m.gin_channels is not None
        self.gin_channels = m.gin_channels
        self.enc_p = TextEncoder(768 if version == "v2" else 1024, m.inter_channels, m.hidden_channels, m.filter_channels, m.n_heads, m.n_layers, m.kernel_size)
        self.dec = NSFGenerator(
            m.inter_channels, m.resblock_kernel_sizes, m.resblock_dilation_sizes, m.upsample_rates,
            m.upsample_initial_channel, m.upsample_kernel_sizes, sr=TRAINING_SAMPLE_RATE, bigvgan=(version == "v3"), gin_channels=m.gin_channels,
        )
        self.flow = ResidualCouplingBlock(lambda: ResidualCouplingLayer(m.inter_channels, m.hidden_channels, 5, 1, 3, gin_channels=m.gin_channels or 0))
        self.emb_g = nn.Embedding(m.spk_embed_dim, m.gin_channels)

    def infer(self, phone: torch.Tensor, phone_lengths: torch.Tensor, pitch: torch.Tensor, nsff0: torch.Tensor) -> torch.Tensor:
        g = self.emb_g(torch.zeros((), dtype=torch.int32, device=phone.device)).reshape(1, self.gin_channels, 1).expand(phone.shape[0], -1, -1)
        m_p, logs_p, x_mask = self.enc_p(phone, pitch, phone_lengths)
        z = self.flow(sample_prior(m_p, logs_p, x_mask), x_mask, g=g, reverse=True)
        return self.dec(z * x_mask, nsff0, g=g)
