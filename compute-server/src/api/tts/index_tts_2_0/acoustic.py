from collections import OrderedDict

import torch
from torch import Tensor, nn
from torch.nn import functional as F

from api.nn import WeightNormConv1d, WeightNormLinear, rms_norm, sequence_mask, sinusoidal_freqs, wavenet_residual
from api.tts.index_cuda_graph import CudaGraphCache, replay_cuda_graph


class RMSNorm(nn.Module):
    def __init__(self, dim: int, eps: float = 1e-5) -> None:
        super().__init__()
        self.eps, self.weight = eps, nn.Parameter(torch.ones(dim))

    def forward(self, x: Tensor) -> Tensor:
        return rms_norm(x, self.weight, self.eps)


class AdaptiveLayerNorm(nn.Module):
    def __init__(self, dim: int) -> None:
        super().__init__()
        self.project_layer, self.norm, self.d_model, self.use_triton = nn.Linear(dim, 2 * dim), RMSNorm(dim), dim, False

    def forward(self, values: Tensor, condition: Tensor) -> Tensor:
        weight, bias = self.project_layer(condition).split(self.d_model, dim=-1)
        if self.use_triton:
            from api.tts.index_triton import adaptive_rms_norm

            return adaptive_rms_norm(values, weight, bias, self.norm.weight, self.norm.eps)
        return weight * self.norm(values) + bias


def _apply_rotary(values: Tensor, rotations: Tensor) -> Tensor:
    p = values.float().reshape(*values.shape[:-1], -1, 2)
    r = rotations.view(1, p.size(1), 1, p.size(3), 2)
    return torch.stack((p[..., 0] * r[..., 0] - p[..., 1] * r[..., 1], p[..., 1] * r[..., 0] + p[..., 0] * r[..., 1]), dim=-1).flatten(3).to(values.dtype)


class Attention(nn.Module):
    def __init__(self, dim: int, heads: int, head_dim: int) -> None:
        super().__init__()
        self.wqkv, self.wo = nn.Linear(dim, 3 * dim, bias=False), nn.Linear(dim, dim, bias=False)
        self.n_head, self.head_dim = heads, head_dim

    def forward(self, values: Tensor, rotations: Tensor, mask: Tensor) -> Tensor:
        b, t, _ = values.shape
        q, k, v = (x.view(b, t, self.n_head, self.head_dim) for x in self.wqkv(values).chunk(3, dim=-1))
        out = F.scaled_dot_product_attention(_apply_rotary(q, rotations).transpose(1, 2), _apply_rotary(k, rotations).transpose(1, 2), v.transpose(1, 2), attn_mask=mask, dropout_p=0.0)
        return self.wo(out.transpose(1, 2).contiguous().view(b, t, -1))


class FeedForward(nn.Module):
    def __init__(self, dim: int, hidden: int) -> None:
        super().__init__()
        self.w1, self.w3, self.w2 = nn.Linear(dim, hidden, bias=False), nn.Linear(dim, hidden, bias=False), nn.Linear(hidden, dim, bias=False)

    def forward(self, x: Tensor) -> Tensor:
        return self.w2(F.silu(self.w1(x)) * self.w3(x))


class TransformerBlock(nn.Module):
    def __init__(self, dim: int, heads: int, head_dim: int, hidden: int) -> None:
        super().__init__()
        self.attention, self.feed_forward = Attention(dim, heads, head_dim), FeedForward(dim, hidden)
        self.ffn_norm, self.attention_norm = AdaptiveLayerNorm(dim), AdaptiveLayerNorm(dim)
        self.skip_in_linear = nn.Linear(2 * dim, dim)

    def forward(self, x: Tensor, cond: Tensor, rot: Tensor, mask: Tensor, skip: Tensor | None) -> Tensor:
        if skip is not None:
            x = self.skip_in_linear(torch.cat((x, skip), dim=-1))
        x = x + self.attention(self.attention_norm(x, cond), rot, mask)
        return x + self.feed_forward(self.ffn_norm(x, cond))


class Transformer(nn.Module):
    def __init__(self, seq_len: int, layers: int, heads: int, dim: int) -> None:
        super().__init__()
        raw_hidden = int(8 * dim / 3)
        hidden, head_dim = raw_hidden + (-raw_hidden % 256), dim // heads
        self.layers = nn.ModuleList(TransformerBlock(dim, heads, head_dim, hidden) for _ in range(layers))
        self.norm = AdaptiveLayerNorm(dim)
        self._seq_len, self._head_dim = seq_len, head_dim
        self._rotations: Tensor | None = None

    def prepare(self, device: torch.device, dtype: torch.dtype) -> None:
        phases = torch.outer(torch.arange(self._seq_len), sinusoidal_freqs(self._head_dim))
        c = torch.polar(torch.ones_like(phases), phases)
        self._rotations = torch.stack((c.real, c.imag), dim=-1).to(device=device, dtype=dtype)

    def forward(self, x: Tensor, cond: Tensor, positions: Tensor, mask: Tensor) -> Tensor:
        if self._rotations is None:
            raise RuntimeError("The acoustic transformer must be prepared before inference")
        rot, emitted, mid = self._rotations[positions], [], len(self.layers) // 2
        for i, layer in enumerate(self.layers):
            x = layer(x, cond, rot, mask, emitted.pop() if i > mid else None)
            if i < mid:
                emitted.append(x)
        return self.norm(x, cond)


class NormConv1d(nn.Module):
    def __init__(self, in_ch: int, out_ch: int, k: int, dilation: int) -> None:
        super().__init__()
        self.conv = WeightNormConv1d(in_ch, out_ch, k, dilation=dilation)

    def forward(self, x: Tensor) -> Tensor:
        return self.conv(x)


class SConv1d(nn.Module):
    def __init__(self, in_ch: int, out_ch: int, k: int, dilation: int = 1) -> None:
        super().__init__()
        self.conv = NormConv1d(in_ch, out_ch, k, dilation)
        pad = (k - 1) * dilation
        self._pad = (pad - pad // 2, pad // 2)

    def forward(self, x: Tensor) -> Tensor:
        return self.conv(F.pad(x, self._pad, mode="reflect"))


class WN(nn.Module):
    def __init__(self, hidden: int = 512, kernel_size: int = 5, layers: int = 8) -> None:
        super().__init__()
        self.hidden_channels = hidden
        self.in_layers = nn.ModuleList(SConv1d(hidden, 2 * hidden, kernel_size) for _ in range(layers))
        self.res_skip_layers = nn.ModuleList(SConv1d(hidden, 2 * hidden if i < layers - 1 else hidden, 1) for i in range(layers))
        self.drop = nn.Dropout(0.2)
        self.cond_layer = SConv1d(hidden, 2 * hidden * layers, 1)

    def forward(self, x: Tensor, mask: Tensor, cond: Tensor) -> Tensor:
        return wavenet_residual(x, mask, self.in_layers, self.res_skip_layers, self.cond_layer(cond), self.hidden_channels, self.drop)


class TimestepEmbedder(nn.Module):
    freqs: Tensor

    def __init__(self, hidden: int, freq_size: int = 256) -> None:
        super().__init__()
        self.mlp = nn.Sequential(nn.Linear(freq_size, hidden), nn.SiLU(), nn.Linear(hidden, hidden))
        self.register_buffer("freqs", sinusoidal_freqs(freq_size))

    def forward(self, timesteps: Tensor) -> Tensor:
        args = 1_000 * timesteps[:, None].float() * self.freqs[None]
        return self.mlp(torch.cat((torch.cos(args), torch.sin(args)), dim=-1).to(dtype=self.freqs.dtype))


class FinalLayer(nn.Module):
    def __init__(self, hidden: int) -> None:
        super().__init__()
        self.norm_final = nn.LayerNorm(hidden, elementwise_affine=False, eps=1e-6)
        self.linear = WeightNormLinear(hidden, hidden)
        self.adaLN_modulation = nn.Sequential(nn.SiLU(), nn.Linear(hidden, 2 * hidden))

    def forward(self, x: Tensor, cond: Tensor) -> Tensor:
        shift, scale = self.adaLN_modulation(cond).chunk(2, dim=1)
        return self.linear(self.norm_final(x) * (1 + scale.unsqueeze(1)) + shift.unsqueeze(1))


class DiffusionTransformer(nn.Module):
    input_pos: Tensor

    def __init__(self) -> None:
        super().__init__()
        h, mel, seq = 512, 80, 16_384
        self.transformer = Transformer(seq, 13, 8, h)
        self.x_embedder = WeightNormLinear(mel, h)
        self.cond_embedder = nn.Embedding(1_024, h)
        self.cond_projection = nn.Linear(h, h)
        self.t_embedder, self.t_embedder2 = TimestepEmbedder(h), TimestepEmbedder(h)
        self.register_buffer("input_pos", torch.arange(seq))
        self.conv1, self.conv2 = nn.Linear(h, h), nn.Conv1d(h, mel, 1)
        self.wavenet, self.final_layer = WN(h), FinalLayer(h)
        self.res_projection = nn.Linear(h, h)
        self.content_mask_embedder = nn.Embedding(1, h)
        self.skip_linear = nn.Linear(h + mel, h)
        self.cond_x_merge_linear = nn.Linear(h + 2 * mel + 192, h)

    def prepare(self) -> None:
        param = self.transformer.norm.project_layer.weight
        self.transformer.prepare(param.device, param.dtype)

    def forward(self, noise: Tensor, prompt: Tensor, lengths: Tensor, timestep: Tensor, style: Tensor, condition: Tensor) -> Tensor:
        batch, _, length = noise.shape
        t_cond, noise_t = self.t_embedder(timestep), noise.transpose(1, 2)
        x = self.cond_x_merge_linear(torch.cat((noise_t, prompt.transpose(1, 2), self.cond_projection(condition), style[:, None, :].expand(batch, length, -1)), dim=-1))
        wn_mask = sequence_mask(lengths, x.size(1)).to(noise.device).unsqueeze(1)
        x = self.transformer(x, t_cond.unsqueeze(1), self.input_pos[: x.size(1)], wn_mask[:, None, :].expand(-1, 1, x.size(1), -1))
        x = self.skip_linear(torch.cat((x, noise_t), dim=-1))
        gen = self.wavenet(self.conv1(x).transpose(1, 2), wn_mask, self.t_embedder2(timestep).unsqueeze(2)).transpose(1, 2)
        return self.conv2(self.final_layer(gen + self.res_projection(x), t_cond).transpose(1, 2))


class ConditionalFlowMatching(nn.Module):
    def __init__(self) -> None:
        super().__init__()
        self.estimator, self.use_cuda_graph = DiffusionTransformer(), False
        self._cuda_graphs: CudaGraphCache = OrderedDict()

    @torch.inference_mode()
    def generate(self, condition: Tensor, lengths: Tensor, prompt: Tensor, style: Tensor) -> Tensor:
        sample = torch.randn(condition.shape[0], 80, condition.shape[1], device=condition.device, dtype=condition.dtype)
        if self.use_cuda_graph:
            return replay_cuda_graph(self._cuda_graphs, self._integrate, (sample, condition, lengths, prompt, style))
        return self._integrate(sample, condition, lengths, prompt, style)

    def _integrate(self, sample: Tensor, condition: Tensor, lengths: Tensor, prompt: Tensor, style: Tensor) -> Tensor:
        times = torch.linspace(0, 1, 26, device=condition.device, dtype=condition.dtype)
        plen = prompt.size(-1)
        prompt_vals = torch.zeros_like(sample)
        prompt_vals[..., :plen] = prompt[..., :plen]
        sample[..., :plen] = 0
        time = times[0]
        for step in range(1, len(times)):
            delta = times[step] - times[step - 1]
            pred, uncond = self.estimator(
                torch.cat((sample, sample), dim=0), torch.cat((prompt_vals, torch.zeros_like(prompt_vals)), dim=0),
                lengths, torch.stack((time, time)),
                torch.cat((style, torch.zeros_like(style)), dim=0), torch.cat((condition, torch.zeros_like(condition)), dim=0),
            ).chunk(2, dim=0)
            sample = sample + delta * (1.7 * pred - 0.7 * uncond)
            time = time + delta
            sample[:, :, :plen] = 0
        return sample


class InterpolateRegulator(nn.Module):
    def __init__(self, channels: int = 512) -> None:
        super().__init__()
        self.model = nn.Sequential(
            *(m for _ in range(4) for m in (nn.Conv1d(channels, channels, 3, 1, 1), nn.GroupNorm(1, channels), nn.Mish())),
            nn.Conv1d(channels, channels, 1, 1),
        )
        self.embedding = nn.Embedding(2_048, channels)
        self.mask_token = nn.Parameter(torch.zeros(1, channels))
        self.content_in_proj = nn.Linear(1_024, channels)

    def forward(self, inputs: Tensor, lengths: Tensor) -> Tensor:
        mask = sequence_mask(lengths).unsqueeze(-1)
        interp = F.interpolate(self.content_in_proj(inputs).transpose(1, 2).contiguous(), size=int(lengths.max()), mode="nearest")
        return self.model(interp).transpose(1, 2).contiguous() * mask


class AcousticModel(nn.Module):
    def __init__(self) -> None:
        super().__init__()
        self.models = nn.ModuleDict({
            "cfm": ConditionalFlowMatching(),
            "length_regulator": InterpolateRegulator(),
            "gpt_layer": nn.Sequential(nn.Linear(1_280, 256), nn.Linear(256, 128), nn.Linear(128, 1_024)),
        })

    def prepare(self) -> None:
        assert isinstance(cfm := self.models["cfm"], ConditionalFlowMatching)
        cfm.estimator.prepare()

    def project_gpt_latent(self, latent: Tensor) -> Tensor: return self.models["gpt_layer"](latent)
    def regulate_length(self, embeddings: Tensor, lengths: Tensor) -> Tensor: return self.models["length_regulator"](embeddings, lengths)

    def generate_mel(self, condition: Tensor, lengths: Tensor, prompt: Tensor, style: Tensor) -> Tensor:
        assert isinstance(cfm := self.models["cfm"], ConditionalFlowMatching)
        return cfm.generate(condition, lengths, prompt, style)
