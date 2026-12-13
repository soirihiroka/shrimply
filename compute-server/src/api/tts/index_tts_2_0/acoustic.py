from collections import OrderedDict
from dataclasses import dataclass
import math

import torch
from torch import Tensor, nn
from torch.nn import functional as F

from api.nn import WeightNormConv1d, WeightNormLinear, sequence_mask
from api.tts.index_cuda_graph import CudaGraphCache, replay_cuda_graph


class RMSNorm(nn.Module):
    def __init__(self, dim: int, eps: float) -> None:
        super().__init__()
        self.eps = eps
        self.weight = nn.Parameter(torch.ones(dim))

    def forward(self, x: Tensor) -> Tensor:
        xf = x.float()
        return (xf * torch.rsqrt(xf.square().mean(dim=-1, keepdim=True) + self.eps)).to(x.dtype) * self.weight


class AdaptiveLayerNorm(nn.Module):
    def __init__(self, dim: int, eps: float) -> None:
        super().__init__()
        self.project_layer = nn.Linear(dim, 2 * dim)
        self.norm = RMSNorm(dim, eps)
        self.d_model = dim
        self.use_triton = False

    def forward(self, values: Tensor, condition: Tensor) -> Tensor:
        weight, bias = self.project_layer(condition).split(self.d_model, dim=-1)
        if self.use_triton:
            from api.tts.index_triton import adaptive_rms_norm

            return adaptive_rms_norm(values, weight, bias, self.norm.weight, self.norm.eps)
        return weight * self.norm(values) + bias


def _apply_rotary(values: Tensor, rotations: Tensor) -> Tensor:
    paired = values.float().reshape(*values.shape[:-1], -1, 2)
    rot = rotations.view(1, paired.size(1), 1, paired.size(3), 2)
    out = torch.stack(
        (paired[..., 0] * rot[..., 0] - paired[..., 1] * rot[..., 1],
         paired[..., 1] * rot[..., 0] + paired[..., 0] * rot[..., 1]),
        dim=-1,
    )
    return out.flatten(3).to(values.dtype)


class Attention(nn.Module):
    def __init__(self, dim: int, heads: int, head_dim: int) -> None:
        super().__init__()
        if dim != heads * head_dim:
            raise ValueError("The transformer dimension must equal heads times head dimension")
        self.wqkv = nn.Linear(dim, 3 * dim, bias=False)
        self.wo = nn.Linear(dim, dim, bias=False)
        self.n_head = heads
        self.head_dim = head_dim

    def forward(self, values: Tensor, rotations: Tensor, mask: Tensor) -> Tensor:
        b, t, _ = values.shape
        q, k, v = (x.view(b, t, self.n_head, self.head_dim) for x in self.wqkv(values).chunk(3, dim=-1))
        q = _apply_rotary(q, rotations).transpose(1, 2)
        k = _apply_rotary(k, rotations).transpose(1, 2)
        out = F.scaled_dot_product_attention(q, k, v.transpose(1, 2), attn_mask=mask, dropout_p=0.0)
        return self.wo(out.transpose(1, 2).contiguous().view(b, t, -1))


class FeedForward(nn.Module):
    def __init__(self, dim: int, hidden: int) -> None:
        super().__init__()
        self.w1 = nn.Linear(dim, hidden, bias=False)
        self.w3 = nn.Linear(dim, hidden, bias=False)
        self.w2 = nn.Linear(hidden, dim, bias=False)

    def forward(self, x: Tensor) -> Tensor:
        return self.w2(F.silu(self.w1(x)) * self.w3(x))


class TransformerBlock(nn.Module):
    def __init__(self, dim: int, heads: int, head_dim: int, hidden: int, eps: float, skip: bool) -> None:
        super().__init__()
        self.attention = Attention(dim, heads, head_dim)
        self.feed_forward = FeedForward(dim, hidden)
        self.ffn_norm = AdaptiveLayerNorm(dim, eps)
        self.attention_norm = AdaptiveLayerNorm(dim, eps)
        self.uvit_skip_connection = skip
        if skip:
            self.skip_in_linear = nn.Linear(2 * dim, dim)

    def forward(self, x: Tensor, cond: Tensor, rot: Tensor, mask: Tensor, skip: Tensor | None) -> Tensor:
        if self.uvit_skip_connection and skip is not None:
            x = self.skip_in_linear(torch.cat((x, skip), dim=-1))
        x = x + self.attention(self.attention_norm(x, cond), rot, mask)
        return x + self.feed_forward(self.ffn_norm(x, cond))


class Transformer(nn.Module):
    def __init__(
        self, seq_len: int, layers: int, heads: int, dim: int, skip: bool = True, rope_base: int = 10_000, eps: float = 1e-5
    ) -> None:
        super().__init__()
        raw_hidden = int(8 * dim / 3)
        hidden = raw_hidden + (-raw_hidden % 256)
        head_dim = dim // heads
        self.layers = nn.ModuleList(TransformerBlock(dim, heads, head_dim, hidden, eps, skip) for _ in range(layers))
        self.norm = AdaptiveLayerNorm(dim, eps)
        self._seq_len, self._head_dim, self._rope_base, self._skip = seq_len, head_dim, rope_base, skip
        self._rotations: Tensor | None = None

    def prepare(self, device: torch.device, dtype: torch.dtype) -> None:
        freqs = 1.0 / (self._rope_base ** (torch.arange(0, self._head_dim, 2, dtype=torch.float32) / self._head_dim))
        phases = torch.outer(torch.arange(self._seq_len), freqs)
        c = torch.polar(torch.ones_like(phases), phases)
        self._rotations = torch.stack((c.real, c.imag), dim=-1).to(device=device, dtype=dtype)

    def forward(self, x: Tensor, cond: Tensor, positions: Tensor, mask: Tensor) -> Tensor:
        if self._rotations is None:
            raise RuntimeError("The acoustic transformer must be prepared before inference")
        rot = self._rotations[positions]
        emitted: list[Tensor] = []
        mid = len(self.layers) // 2
        for i, layer in enumerate(self.layers):
            skip = emitted.pop() if self._skip and i > mid else None
            x = layer(x, cond, rot, mask, skip)
            if self._skip and i < mid:
                emitted.append(x)
        return self.norm(x, cond)


class NormConv1d(nn.Module):
    def __init__(self, in_ch: int, out_ch: int, k: int, dilation: int) -> None:
        super().__init__()
        self.conv = WeightNormConv1d(in_ch, out_ch, k, dilation=dilation)
        self.norm = nn.Identity()

    def forward(self, x: Tensor) -> Tensor:
        return self.norm(self.conv(x))


class SConv1d(nn.Module):
    def __init__(self, in_ch: int, out_ch: int, k: int, dilation: int = 1) -> None:
        super().__init__()
        self.conv = NormConv1d(in_ch, out_ch, k, dilation)
        pad = (k - 1) * dilation
        self._pad = (pad - pad // 2, pad // 2)

    def forward(self, x: Tensor) -> Tensor:
        return self.conv(F.pad(x, self._pad, mode="reflect"))


class WN(nn.Module):
    def __init__(self, hidden: int, kernel_size: int, dilation_rate: int, layers: int, cond_ch: int, dropout: float) -> None:
        super().__init__()
        if kernel_size % 2 != 1:
            raise ValueError("WaveNet requires an odd kernel size")
        self.hidden_channels, self.n_layers = hidden, layers
        self.in_layers = nn.ModuleList(SConv1d(hidden, 2 * hidden, kernel_size, dilation_rate**i) for i in range(layers))
        self.res_skip_layers = nn.ModuleList(
            SConv1d(hidden, 2 * hidden if i < layers - 1 else hidden, 1) for i in range(layers)
        )
        self.drop = nn.Dropout(dropout)
        self.cond_layer = SConv1d(cond_ch, 2 * hidden * layers, 1)

    def forward(self, x: Tensor, mask: Tensor, cond: Tensor) -> Tensor:
        out = torch.zeros_like(x)
        cond_all = self.cond_layer(cond)
        h = self.hidden_channels
        for i in range(self.n_layers):
            act = self.in_layers[i](x) + cond_all[:, i * 2 * h : (i + 1) * 2 * h, :]
            t, s = act.split(h, dim=1)
            res_skip = self.res_skip_layers[i](self.drop(torch.tanh(t) * torch.sigmoid(s)))
            if i < self.n_layers - 1:
                x = (x + res_skip[:, :h, :]) * mask
                out = out + res_skip[:, h:, :]
            else:
                out = out + res_skip
        return out * mask


class TimestepEmbedder(nn.Module):
    freqs: Tensor

    def __init__(self, hidden: int, freq_size: int = 256) -> None:
        super().__init__()
        self.mlp = nn.Sequential(nn.Linear(freq_size, hidden), nn.SiLU(), nn.Linear(hidden, hidden))
        self.frequency_embedding_size = freq_size
        half = freq_size // 2
        self.register_buffer("freqs", torch.exp(-math.log(10_000) * torch.arange(half, dtype=torch.float32) / half))

    def forward(self, timesteps: Tensor) -> Tensor:
        args = 1_000 * timesteps[:, None].float() * self.freqs[None]
        emb = torch.cat((torch.cos(args), torch.sin(args)), dim=-1)
        if self.frequency_embedding_size % 2:
            emb = torch.cat((emb, torch.zeros_like(emb[:, :1])), dim=-1)
        return self.mlp(emb.to(dtype=self.freqs.dtype))


class FinalLayer(nn.Module):
    def __init__(self, hidden: int) -> None:
        super().__init__()
        self.norm_final = nn.LayerNorm(hidden, elementwise_affine=False, eps=1e-6)
        self.linear = WeightNormLinear(hidden, hidden)
        self.adaLN_modulation = nn.Sequential(nn.SiLU(), nn.Linear(hidden, 2 * hidden))

    def forward(self, x: Tensor, cond: Tensor) -> Tensor:
        shift, scale = self.adaLN_modulation(cond).chunk(2, dim=1)
        return self.linear(self.norm_final(x) * (1 + scale.unsqueeze(1)) + shift.unsqueeze(1))


@dataclass(frozen=True, slots=True)
class DiffusionTransformerConfig:
    mel_channels: int = 80
    hidden_dimension: int = 512
    heads: int = 8
    layers: int = 13
    content_codebook_size: int = 1_024
    content_dimension: int = 512
    style_dimension: int = 192
    sequence_length: int = 16_384
    wavenet_hidden_dimension: int = 512
    wavenet_kernel_size: int = 5
    wavenet_dilation_rate: int = 1
    wavenet_layers: int = 8
    wavenet_dropout: float = 0.2


class DiffusionTransformer(nn.Module):
    input_pos: Tensor

    def __init__(self, cfg: DiffusionTransformerConfig = DiffusionTransformerConfig()) -> None:
        super().__init__()
        h, wn_h, mel = cfg.hidden_dimension, cfg.wavenet_hidden_dimension, cfg.mel_channels
        self.in_channels = self.out_channels = mel
        self.transformer = Transformer(cfg.sequence_length, cfg.layers, cfg.heads, h)
        self.x_embedder = WeightNormLinear(mel, h)
        self.cond_embedder = nn.Embedding(cfg.content_codebook_size, h)
        self.cond_projection = nn.Linear(cfg.content_dimension, h)
        self.t_embedder = TimestepEmbedder(h)
        self.register_buffer("input_pos", torch.arange(cfg.sequence_length))
        self.t_embedder2 = TimestepEmbedder(wn_h)
        self.conv1 = nn.Linear(h, wn_h)
        self.conv2 = nn.Conv1d(wn_h, mel, 1)
        self.wavenet = WN(wn_h, cfg.wavenet_kernel_size, cfg.wavenet_dilation_rate, cfg.wavenet_layers, wn_h, cfg.wavenet_dropout)
        self.final_layer = FinalLayer(wn_h)
        self.res_projection = nn.Linear(h, wn_h)
        self.content_mask_embedder = nn.Embedding(1, h)
        self.skip_linear = nn.Linear(h + mel, h)
        self.cond_x_merge_linear = nn.Linear(h + 2 * mel + cfg.style_dimension, h)

    def prepare(self) -> None:
        param = self.transformer.norm.project_layer.weight
        self.transformer.prepare(param.device, param.dtype)

    def forward(self, noise: Tensor, prompt: Tensor, lengths: Tensor, timestep: Tensor, style: Tensor, condition: Tensor) -> Tensor:
        batch, _, length = noise.shape
        t_cond = self.t_embedder(timestep)
        noise_t = noise.transpose(1, 2)
        merged = torch.cat(
            (noise_t, prompt.transpose(1, 2), self.cond_projection(condition), style[:, None, :].expand(batch, length, -1)),
            dim=-1,
        )
        x = self.cond_x_merge_linear(merged)
        wn_mask = sequence_mask(lengths, x.size(1)).to(noise.device).unsqueeze(1)
        attn_mask = wn_mask[:, None, :].expand(-1, 1, x.size(1), -1)
        x = self.transformer(x, t_cond.unsqueeze(1), self.input_pos[: x.size(1)], attn_mask)
        x = self.skip_linear(torch.cat((x, noise_t), dim=-1))
        gen = self.wavenet(self.conv1(x).transpose(1, 2), wn_mask, self.t_embedder2(timestep).unsqueeze(2)).transpose(1, 2)
        return self.conv2(self.final_layer(gen + self.res_projection(x), t_cond).transpose(1, 2))


class ConditionalFlowMatching(nn.Module):
    def __init__(self, config: DiffusionTransformerConfig = DiffusionTransformerConfig()) -> None:
        super().__init__()
        self.estimator = DiffusionTransformer(config)
        self.in_channels = config.mel_channels
        self.use_cuda_graph = False
        self._cuda_graphs: CudaGraphCache = OrderedDict()

    @torch.inference_mode()
    def generate(
        self, condition: Tensor, lengths: Tensor, prompt: Tensor, style: Tensor,
        steps: int = 25, temperature: float = 1.0, guidance: float = 0.7,
    ) -> Tensor:
        if steps < 1:
            raise ValueError("Diffusion steps must be positive")
        sample = torch.randn(
            condition.shape[0], self.in_channels, condition.shape[1], device=condition.device, dtype=condition.dtype
        ) * temperature
        if self.use_cuda_graph:
            if steps != 25 or temperature != 1.0 or guidance != 0.7:
                raise ValueError("IndexTTS CUDA Graph requires the production flow settings")
            return replay_cuda_graph(
                self._cuda_graphs,
                lambda s, c, ln, p, st: self._integrate(s, c, ln, p, st, 25, 0.7),
                (sample, condition, lengths, prompt, style),
            )
        return self._integrate(sample, condition, lengths, prompt, style, steps, guidance)

    def _integrate(
        self, sample: Tensor, condition: Tensor, lengths: Tensor, prompt: Tensor, style: Tensor, steps: int, guidance: float
    ) -> Tensor:
        times = torch.linspace(0, 1, steps + 1, device=condition.device, dtype=condition.dtype)
        plen = prompt.size(-1)
        prompt_vals = torch.zeros_like(sample)
        prompt_vals[..., :plen] = prompt[..., :plen]
        sample[..., :plen] = 0
        time = times[0]
        for step in range(1, len(times)):
            delta = times[step] - times[step - 1]
            if guidance > 0:
                pred, uncond = self.estimator(
                    torch.cat((sample, sample), dim=0),
                    torch.cat((prompt_vals, torch.zeros_like(prompt_vals)), dim=0),
                    lengths,
                    torch.stack((time, time)),
                    torch.cat((style, torch.zeros_like(style)), dim=0),
                    torch.cat((condition, torch.zeros_like(condition)), dim=0),
                ).chunk(2, dim=0)
                deriv = (1 + guidance) * pred - guidance * uncond
            else:
                deriv = self.estimator(sample, prompt_vals, lengths, time.unsqueeze(0), style, condition)
            sample = sample + delta * deriv
            time = time + delta
            sample[:, :, :plen] = 0
        return sample


class InterpolateRegulator(nn.Module):
    def __init__(self, channels: int = 512, sampling_ratios: tuple[int, ...] = (1, 1, 1, 1), in_channels: int = 1_024, codebook_size: int = 2_048) -> None:
        super().__init__()
        layers: list[nn.Module] = []
        for _ in sampling_ratios:
            layers.extend((nn.Conv1d(channels, channels, 3, 1, 1), nn.GroupNorm(1, channels), nn.Mish()))
        layers.append(nn.Conv1d(channels, channels, 1, 1))
        self.model = nn.Sequential(*layers)
        self.embedding = nn.Embedding(codebook_size, channels)
        self.mask_token = nn.Parameter(torch.zeros(1, channels))
        self.content_in_proj = nn.Linear(in_channels, channels)

    def forward(self, inputs: Tensor, lengths: Tensor) -> Tensor:
        projected = self.content_in_proj(inputs)
        mask = sequence_mask(lengths).unsqueeze(-1)
        interpolated = F.interpolate(projected.transpose(1, 2).contiguous(), size=int(lengths.max()), mode="nearest")
        return self.model(interpolated).transpose(1, 2).contiguous() * mask


class AcousticModel(nn.Module):
    def __init__(self) -> None:
        super().__init__()
        self.models = nn.ModuleDict(
            {
                "cfm": ConditionalFlowMatching(),
                "length_regulator": InterpolateRegulator(),
                "gpt_layer": nn.Sequential(nn.Linear(1_280, 256), nn.Linear(256, 128), nn.Linear(128, 1_024)),
            }
        )

    def _cfm(self) -> ConditionalFlowMatching:
        flow = self.models["cfm"]
        if not isinstance(flow, ConditionalFlowMatching):
            raise TypeError("Acoustic model has an invalid flow component")
        return flow

    def prepare(self) -> None:
        self._cfm().estimator.prepare()

    def project_gpt_latent(self, latent: Tensor) -> Tensor:
        return self.models["gpt_layer"](latent)

    def regulate_length(self, embeddings: Tensor, lengths: Tensor) -> Tensor:
        regulator = self.models["length_regulator"]
        if not isinstance(regulator, InterpolateRegulator):
            raise TypeError("Acoustic model has an invalid length regulator")
        return regulator(embeddings, lengths)

    def generate_mel(self, condition: Tensor, lengths: Tensor, prompt: Tensor, style: Tensor) -> Tensor:
        return self._cfm().generate(condition, lengths, prompt, style)
