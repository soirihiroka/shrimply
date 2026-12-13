import torch
from torch import Tensor, nn
from torch.nn import functional as F

from api.nn import WeightNormConv1d


class FactorizedVectorQuantize(nn.Module):
    def __init__(self, input_dim: int, codebook_size: int, codebook_dim: int, use_l2_normalize: bool = True) -> None:
        super().__init__()
        self.use_l2_normlize = use_l2_normalize
        self.in_project: nn.Module = WeightNormConv1d(input_dim, codebook_dim) if input_dim != codebook_dim else nn.Identity()
        self.out_project: nn.Module = WeightNormConv1d(codebook_dim, input_dim) if input_dim != codebook_dim else nn.Identity()
        self.codebook = nn.Embedding(codebook_size, codebook_dim)

    def decode_code(self, indices: Tensor) -> Tensor:
        return F.embedding(indices, self.codebook.weight).transpose(1, 2)

    def forward(self, inputs: Tensor) -> tuple[Tensor, Tensor]:
        proj = self.in_project(inputs)
        b, d, t = proj.shape
        enc = proj.transpose(1, 2).reshape(b * t, d)
        cb = self.codebook.weight
        if self.use_l2_normlize:
            enc, cb = F.normalize(enc), F.normalize(cb)
        dist = enc.square().sum(1, keepdim=True) - 2 * enc @ cb.t() + cb.square().sum(1, keepdim=True).t()
        indices = (-dist).max(1).indices.reshape(b, t)
        quant = self.decode_code(indices)
        return self.out_project(proj + (quant - proj).detach()), indices

    def vq2emb(self, indices: Tensor) -> Tensor:
        return self.out_project(self.decode_code(indices))


class ResidualVQ(nn.Module):
    def __init__(self, input_dim: int, codebook_size: int, codebook_dim: int, num_quantizers: int = 1) -> None:
        super().__init__()
        self.quantizers = nn.ModuleList(
            FactorizedVectorQuantize(input_dim, codebook_size, codebook_dim) for _ in range(num_quantizers)
        )

    def forward(self, inputs: Tensor) -> tuple[Tensor, Tensor]:
        quantized, residual = torch.zeros_like(inputs), inputs
        indices: list[Tensor] = []
        for module in self.quantizers:
            if not isinstance(module, FactorizedVectorQuantize):
                raise TypeError("Semantic codec has an invalid quantizer")
            layer, layer_idx = module(residual)
            quantized, residual = quantized + layer, residual - layer
            indices.append(layer_idx)
        return quantized, torch.stack(indices)

    def vq2emb(self, indices: Tensor) -> Tensor:
        quantized: Tensor | None = None
        for i, module in enumerate(self.quantizers):
            if not isinstance(module, FactorizedVectorQuantize):
                raise TypeError("Semantic codec has an invalid quantizer")
            layer = module.vq2emb(indices[i])
            quantized = layer if quantized is None else quantized + layer
        if quantized is None:
            raise RuntimeError("Semantic codec has no quantizers")
        return quantized


class ConvNeXtBlock(nn.Module):
    def __init__(self, dim: int, intermediate_dim: int, layer_scale: float) -> None:
        super().__init__()
        self.dwconv = nn.Conv1d(dim, dim, 7, padding=3, groups=dim)
        self.norm = nn.LayerNorm(dim, eps=1e-6)
        self.pwconv1 = nn.Linear(dim, intermediate_dim)
        self.act = nn.GELU()
        self.pwconv2 = nn.Linear(intermediate_dim, dim)
        self.gamma = nn.Parameter(layer_scale * torch.ones(dim))

    def forward(self, x: Tensor) -> Tensor:
        h = self.pwconv2(self.act(self.pwconv1(self.norm(self.dwconv(x).transpose(1, 2)))))
        return x + (self.gamma * h).transpose(1, 2)


class VocosBackbone(nn.Module):
    def __init__(self, in_ch: int, dim: int, intermediate_dim: int, num_layers: int) -> None:
        super().__init__()
        self.embed = nn.Conv1d(in_ch, dim, 7, padding=3)
        self.norm = nn.LayerNorm(dim, eps=1e-6)
        self.convnext = nn.ModuleList(ConvNeXtBlock(dim, intermediate_dim, 1 / num_layers) for _ in range(num_layers))
        self.final_layer_norm = nn.LayerNorm(dim, eps=1e-6)

    def forward(self, x: Tensor) -> Tensor:
        h = self.norm(self.embed(x).transpose(1, 2)).transpose(1, 2)
        for block in self.convnext:
            h = block(h)
        return self.final_layer_norm(h.transpose(1, 2))


def _codec_branch(hidden_size: int, vocos_dim: int, intermediate_dim: int, num_layers: int) -> nn.Sequential:
    return nn.Sequential(
        VocosBackbone(hidden_size, vocos_dim, intermediate_dim, num_layers),
        nn.Linear(vocos_dim, hidden_size),
    )


class RepCodec(nn.Module):
    def __init__(
        self, codebook_size: int = 8_192, hidden_size: int = 1_024, codebook_dim: int = 8,
        vocos_dim: int = 384, vocos_intermediate_dim: int = 2_048, vocos_num_layers: int = 12,
    ) -> None:
        super().__init__()
        self.encoder = _codec_branch(hidden_size, vocos_dim, vocos_intermediate_dim, vocos_num_layers)
        self.decoder = _codec_branch(hidden_size, vocos_dim, vocos_intermediate_dim, vocos_num_layers)
        self.quantizer = ResidualVQ(hidden_size, codebook_size, codebook_dim)

    def quantize(self, inputs: Tensor) -> tuple[Tensor, Tensor]:
        encoded = self.encoder(inputs.transpose(1, 2)).transpose(1, 2)
        quantized, indices = self.quantizer(encoded)
        if indices.shape[0] != 1:
            raise RuntimeError("IndexTTS 2 semantic codec requires one quantizer")
        return indices.squeeze(0), quantized.transpose(1, 2)


class EnhancedCodec(RepCodec):
    def __init__(
        self, codebook_size: int = 8_192, hidden_size: int = 1_024, codebook_dim: int = 8,
        vocos_dim: int = 384, vocos_intermediate_dim: int = 2_048, vocos_num_layers: int = 12,
    ) -> None:
        super().__init__(codebook_size, hidden_size, codebook_dim, vocos_dim, vocos_intermediate_dim, vocos_num_layers)
        self.down = nn.Conv1d(hidden_size, hidden_size, 3, stride=2, padding=1)
        self.up = nn.Conv1d(hidden_size, hidden_size, 3, stride=1, padding=1)

    def decode(self, codes: Tensor) -> Tensor:
        if codes.ndim == 2:
            codes = codes.unsqueeze(0)
        decoded = self.decoder(self.quantizer.vq2emb(codes)).transpose(1, 2)
        return self.up(F.interpolate(decoded, scale_factor=2, mode="nearest")).transpose(1, 2)
