import math
from typing import Literal

import torch
from torch import nn
from torch.nn import functional as F

from api.nn import get_padding, rms_norm, sequence_mask, sinusoidal_freqs
from api.pneuma.inference.generators import NSFGenerator
from api.pneuma.inference.models_v2 import RMSNorm, ResidualCouplingBlock, SpeakerConditionedSynthesizer, sample_prior
from api.pneuma.inference.runtime import ModelVersion, TRAINING_SAMPLE_RATE, VERSION_CONFIGS

type PneumaModel = SpeakerConditionedSynthesizer | SynthesizerTrnBigVGANV32 | SynthesizerTrnBigVGANV33


class HeadRMSNorm(nn.Module):
    def __init__(self, n_heads: int, head_channels: int, eps: float = 1e-6) -> None:
        super().__init__()
        self.eps, self.weight = eps, nn.Parameter(torch.ones(n_heads, head_channels))

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return rms_norm(x, self.weight[None, :, None, :], self.eps, cast_after=True)


class RotaryEmbedding(nn.Module):
    inv_freq: torch.Tensor

    def __init__(self, head_channels: int, base: float = 10000.0) -> None:
        super().__init__()
        self.register_buffer("inv_freq", sinusoidal_freqs(head_channels, base), persistent=False)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        angles = torch.outer(torch.arange(x.shape[-2], device=x.device, dtype=torch.float32), self.inv_freq.to(device=x.device))
        cos, sin = angles.cos().to(x.dtype)[None, None], angles.sin().to(x.dtype)[None, None]
        xe, xo = x[..., 0::2], x[..., 1::2]
        return torch.stack((xe * cos - xo * sin, xe * sin + xo * cos), dim=-1).flatten(-2)


class V3Attention(nn.Module):
    def __init__(self, channels: int, n_heads: int) -> None:
        super().__init__()
        self.channels, self.n_heads, self.head_channels = channels, n_heads, channels // n_heads
        self.conv_q, self.conv_k, self.conv_v, self.conv_o = (nn.Conv1d(channels, channels, 1) for _ in range(4))
        self.q_norm, self.k_norm = HeadRMSNorm(n_heads, self.head_channels), HeadRMSNorm(n_heads, self.head_channels)
        self.rope = RotaryEmbedding(self.head_channels)

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        b, _, t = x.shape
        proj = lambda layer: layer(x).view(b, self.n_heads, self.head_channels, t).transpose(2, 3)
        q, k, v = self.rope(self.q_norm(proj(self.conv_q))), self.rope(self.k_norm(proj(self.conv_k))), proj(self.conv_v)
        out = F.scaled_dot_product_attention(q, k, v, attn_mask=x_mask.squeeze(1).bool()[:, None, None, :])
        return self.conv_o(out.transpose(2, 3).contiguous().view(b, self.channels, t)) * x_mask


class V3SwiGLUFFN(nn.Module):
    def __init__(self, channels: int, kernel_size: int, ffn_channels: int = 512) -> None:
        super().__init__()
        self.pad = ((kernel_size - 1) // 2, kernel_size // 2) if kernel_size > 1 else None
        self.conv_gate = nn.Conv1d(channels, ffn_channels, kernel_size)
        self.conv_up = nn.Conv1d(channels, ffn_channels, kernel_size)
        self.conv_down = nn.Conv1d(ffn_channels, channels, kernel_size)

    def _pad(self, x: torch.Tensor) -> torch.Tensor:
        return F.pad(x, self.pad) if self.pad is not None else x

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        p = self._pad(x * x_mask)
        return self.conv_down(self._pad(F.silu(self.conv_gate(p)) * self.conv_up(p))) * x_mask


class V3LocalConvBranch(nn.Module):
    def __init__(self, channels: int, *, expanded: bool = False, layer_scale_init: float = 1e-4) -> None:
        super().__init__()
        self.expanded = expanded
        self.norm = RMSNorm(channels)
        self.depthwise = nn.Conv1d(channels, channels, 7, padding=3, groups=channels)
        if expanded:
            self.pointwise_up = nn.Conv1d(channels, channels * 4, 1)
            self.pointwise_down = nn.Conv1d(channels * 4, channels, 1)
        else:
            self.pointwise = nn.Conv1d(channels, channels, 1)
        self.layer_scale = nn.Parameter(torch.full((channels, 1), layer_scale_init))

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        y = self.depthwise(self.norm(x) * x_mask)
        y = self.pointwise_down(F.gelu(self.pointwise_up(y))) if self.expanded else self.pointwise(F.silu(y))
        return y * self.layer_scale.unsqueeze(0) * x_mask


class V3EncoderLayer(nn.Module):
    def __init__(self, ch: int, heads: int, k: int, *, ffn_ch: int, expanded: bool, scale_init: float, res_scale: bool) -> None:
        super().__init__()
        self.use_residual_scale = res_scale
        self.attn_norm, self.attn = RMSNorm(ch), V3Attention(ch, heads)
        self.local = V3LocalConvBranch(ch, expanded=expanded, layer_scale_init=scale_init)
        self.ffn_norm, self.ffn = RMSNorm(ch), V3SwiGLUFFN(ch, k, ffn_channels=ffn_ch)
        if res_scale:
            self.attn_scale = nn.Parameter(torch.full((ch, 1), scale_init))
            self.ffn_scale = nn.Parameter(torch.full((ch, 1), scale_init))

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        attn_out = self.attn(self.attn_norm(x), x_mask)
        x = x + (self.attn_scale.unsqueeze(0) * attn_out if self.use_residual_scale else attn_out)
        x = x + self.local(x, x_mask)
        ffn_out = self.ffn(self.ffn_norm(x), x_mask)
        return (x + (self.ffn_scale.unsqueeze(0) * ffn_out if self.use_residual_scale else ffn_out)) * x_mask


class V3Encoder(nn.Module):
    def __init__(self, hidden: int, n_heads: int, n_layers: int, k: int, *, is_v33: bool) -> None:
        super().__init__()
        self.layers = nn.ModuleList(
            V3EncoderLayer(hidden, n_heads, k, ffn_ch=1024 if is_v33 else 512, expanded=is_v33, scale_init=0.01 if is_v33 else 1e-4, res_scale=is_v33)
            for _ in range(n_layers)
        )

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        x = x * x_mask
        for layer in self.layers:
            x = layer(x, x_mask)
        return x * x_mask


class V32TimestepEmbedding(nn.Module):
    def __init__(self, channels: int, time_channels: int = 256) -> None:
        super().__init__()
        self.time_channels = time_channels
        self.proj = nn.Sequential(nn.Linear(time_channels, channels), nn.SiLU(), nn.Linear(channels, channels))

    def forward(self, t: torch.Tensor) -> torch.Tensor:
        half = self.time_channels // 2
        freqs = torch.exp(torch.arange(half, device=t.device, dtype=torch.float32) * (-math.log(10000.0) / (half - 1)))
        args = t.float().unsqueeze(1) * freqs.unsqueeze(0)
        return self.proj(torch.cat([args.sin(), args.cos()], dim=-1).to(next(self.proj.parameters()).dtype)).to(t.dtype)


class V32AdaRMSNorm(nn.Module):
    def __init__(self, channels: int) -> None:
        super().__init__()
        self.norm = RMSNorm(channels)
        self.modulation = nn.Sequential(nn.SiLU(), nn.Linear(channels, channels * 3))

    def forward(self, x: torch.Tensor, time_emb: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor]:
        shift, scale, gate = self.modulation(time_emb.to(next(self.modulation.parameters()).dtype)).chunk(3, dim=1)
        return self.norm(x) * (1.0 + scale.to(x.dtype).unsqueeze(-1)) + shift.to(x.dtype).unsqueeze(-1), gate.to(x.dtype).unsqueeze(-1)


class V32CFMBlock(nn.Module):
    def __init__(self, channels: int, n_heads: int, kernel_size: int) -> None:
        super().__init__()
        self.attn_norm, self.attn = V32AdaRMSNorm(channels), V3Attention(channels, n_heads)
        self.ffn_norm, self.ffn = V32AdaRMSNorm(channels), V3SwiGLUFFN(channels, kernel_size)

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor, time_emb: torch.Tensor) -> torch.Tensor:
        y, gate = self.attn_norm(x, time_emb)
        x = x + gate * self.attn(y, x_mask)
        y, gate = self.ffn_norm(x, time_emb)
        return (x + gate * self.ffn(y, x_mask)) * x_mask


class V32LatentCFM(nn.Module):
    def __init__(self, channels: int, n_heads: int, kernel_size: int, n_layers: int = 4) -> None:
        super().__init__()
        self.time_embed = V32TimestepEmbedding(channels)
        self.input_proj = nn.Conv1d(channels * 2, channels, 1)
        self.layers = nn.ModuleList(V32CFMBlock(channels, n_heads, kernel_size) for _ in range(n_layers))
        self.out_norm, self.out_proj = RMSNorm(channels), nn.Conv1d(channels, channels, 1)

    def sample(self, content_latent: torch.Tensor, x_mask: torch.Tensor, steps: int = 4) -> torch.Tensor:
        cond = x = content_latent * x_mask
        dt = 1.0 / steps
        for step in range(steps):
            t_emb = self.time_embed(torch.full((x.shape[0],), step * dt, device=x.device, dtype=x.dtype))
            h = self.input_proj(torch.cat([x, cond], dim=1)) * x_mask
            for layer in self.layers:
                h = layer(h, x_mask, t_emb)
            x = (x + self.out_proj(self.out_norm(h)) * x_mask * dt) * x_mask
        return x * x_mask


class V33FlowResidualBlock(nn.Module):
    def __init__(self, channels: int, kernel_size: int, dilation: int) -> None:
        super().__init__()
        self.norm = RMSNorm(channels)
        self.depthwise = nn.Conv1d(channels, channels, kernel_size, dilation=dilation, padding=get_padding(kernel_size, dilation), groups=channels)
        self.gate, self.up, self.down = nn.Conv1d(channels, channels * 4, 1), nn.Conv1d(channels, channels * 4, 1), nn.Conv1d(channels * 4, channels, 1)
        self.layer_scale = nn.Parameter(torch.full((channels, 1), 0.01))

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        y = self.depthwise(self.norm(x) * x_mask)
        return (x + self.layer_scale.unsqueeze(0) * self.down(F.silu(self.gate(y)) * self.up(y))) * x_mask


class V33FlowBackbone(nn.Module):
    def __init__(self, channels: int, kernel_size: int, n_layers: int) -> None:
        super().__init__()
        self.blocks = nn.ModuleList(V33FlowResidualBlock(channels, kernel_size, dilation=kernel_size**i) for i in range(n_layers))

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor) -> torch.Tensor:
        x = x * x_mask
        for block in self.blocks:
            x = block(x, x_mask)
        return x * x_mask


class V33ResidualCouplingLayer(nn.Module):
    def __init__(self, channels: int, hidden: int, kernel_size: int, n_layers: int) -> None:
        super().__init__()
        self.half_channels = channels // 2
        self.pre = nn.Conv1d(self.half_channels, hidden, 1)
        self.backbone = V33FlowBackbone(hidden, kernel_size, n_layers)
        self.post = nn.Conv1d(hidden, self.half_channels, 1)

    def forward(self, x: torch.Tensor, x_mask: torch.Tensor, reverse: bool = False) -> torch.Tensor:
        x0, x1 = torch.split(x, [self.half_channels] * 2, dim=1)
        m = self.post(self.backbone(self.pre(x0) * x_mask, x_mask)) * x_mask
        return torch.cat([x0, ((x1 - m) if reverse else (m + x1)) * x_mask], dim=1) * x_mask


class F0Conditioner(nn.Module):
    def __init__(self, hidden: int) -> None:
        super().__init__()
        self.proj = nn.Sequential(nn.Linear(2, hidden), nn.SiLU(), nn.Linear(hidden, hidden))

    def forward(self, continuous_f0: torch.Tensor) -> torch.Tensor:
        voiced = continuous_f0 > 0.0
        log_min, log_range = math.log(50.0), math.log(1100.0 / 50.0)
        log_f0 = torch.where(voiced, torch.log(continuous_f0.float().clamp_min(1.0)), torch.zeros_like(continuous_f0, dtype=torch.float32))
        norm = torch.where(voiced, ((log_f0 - log_min) / log_range * 2.0 - 1.0).clamp(-1.0, 1.0), torch.zeros_like(log_f0))
        return self.proj(torch.stack([norm, voiced.to(norm.dtype)], dim=-1).to(next(self.proj.parameters()).dtype)).to(continuous_f0.dtype)


class TextEncoderV3(nn.Module):
    def __init__(self, in_ch: int, out_ch: int, hidden: int, n_heads: int, n_layers: int, k: int, *, variant: Literal["v3.2", "v3.3"]) -> None:
        super().__init__()
        self.out_channels = out_ch
        is_v33 = variant == "v3.3"
        bottleneck = hidden if is_v33 else 256
        self.emb_phone = nn.Sequential(nn.LayerNorm(in_ch), nn.Linear(in_ch, bottleneck), nn.SiLU(), nn.Linear(bottleneck, hidden))
        self.f0_conditioner = F0Conditioner(hidden)
        self.activation = nn.SiLU()
        self.encoder = V3Encoder(hidden, n_heads, n_layers, k, is_v33=is_v33)
        self.proj = nn.Conv1d(hidden, out_ch * 2 if is_v33 else out_ch, 1)

    def encode_hidden(self, phone: torch.Tensor, continuous_f0: torch.Tensor, lengths: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor]:
        n = min(phone.shape[1], continuous_f0.shape[1])
        x_phone = self.emb_phone(phone[:, :n, :])
        x = self.activation(x_phone + self.f0_conditioner(continuous_f0[:, :n]).to(x_phone.dtype)).transpose(1, -1)
        x_mask = sequence_mask(lengths.clamp(max=n), x.size(2)).unsqueeze(1).to(x.dtype)
        return self.encoder(x * x_mask, x_mask), x_mask


def _speakerless_decoder(version: Literal["v3.2", "v3.3"]) -> NSFGenerator:
    m = VERSION_CONFIGS[version]
    return NSFGenerator(
        m.inter_channels, m.resblock_kernel_sizes, m.resblock_dilation_sizes, m.upsample_rates,
        m.upsample_initial_channel, m.upsample_kernel_sizes, sr=TRAINING_SAMPLE_RATE, bigvgan=True,
    )


def _trim(phone: torch.Tensor, f0: torch.Tensor, lengths: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
    n = min(phone.shape[1], f0.shape[1], int(lengths.max().item()))
    if n <= 0:
        raise ValueError("Pneuma V3 inference received an empty frame sequence.")
    return phone[:, :n, :], f0[:, :n], lengths.clamp(max=n)


class SynthesizerTrnBigVGANV32(nn.Module):
    def __init__(self) -> None:
        super().__init__()
        m = VERSION_CONFIGS["v3.2"]
        self.enc_p = TextEncoderV3(1024, m.inter_channels, m.hidden_channels, m.n_heads, m.n_layers, m.kernel_size, variant="v3.2")
        self.dec = _speakerless_decoder("v3.2")
        self.cfm = V32LatentCFM(m.inter_channels, m.n_heads, m.kernel_size)

    def infer(self, phone: torch.Tensor, phone_lengths: torch.Tensor, continuous_f0: torch.Tensor) -> torch.Tensor:
        phone, continuous_f0, phone_lengths = _trim(phone, continuous_f0, phone_lengths)
        h, x_mask = self.enc_p.encode_hidden(phone, continuous_f0, phone_lengths)
        z = self.cfm.sample(torch.tanh(self.enc_p.proj(h)) * 3.0 * x_mask, x_mask)
        return self.dec(z * x_mask, continuous_f0[:, : z.shape[-1]])


class SynthesizerTrnBigVGANV33(nn.Module):
    def __init__(self) -> None:
        super().__init__()
        m = VERSION_CONFIGS["v3.3"]
        self.enc_p = TextEncoderV3(1024, m.inter_channels, m.hidden_channels, m.n_heads, m.n_layers, m.kernel_size, variant="v3.3")
        self.dec = _speakerless_decoder("v3.3")
        self.flow = ResidualCouplingBlock(lambda: V33ResidualCouplingLayer(m.inter_channels, m.filter_channels, 5, 3), mask_output=True)

    def infer(self, phone: torch.Tensor, phone_lengths: torch.Tensor, continuous_f0: torch.Tensor) -> torch.Tensor:
        phone, continuous_f0, phone_lengths = _trim(phone, continuous_f0, phone_lengths)
        h, x_mask = self.enc_p.encode_hidden(phone, continuous_f0, phone_lengths)
        m_p, logs_p = torch.split(self.enc_p.proj(h) * x_mask, self.enc_p.out_channels, dim=1)
        z = self.flow(sample_prior(m_p, logs_p, x_mask), x_mask, reverse=True)
        return self.dec(z * x_mask, continuous_f0[:, : z.shape[-1]])


def build_synthesizer(version: ModelVersion) -> PneumaModel:
    if version == "v3.3":
        return SynthesizerTrnBigVGANV33()
    if version == "v3.2":
        return SynthesizerTrnBigVGANV32()
    return SpeakerConditionedSynthesizer(version)
