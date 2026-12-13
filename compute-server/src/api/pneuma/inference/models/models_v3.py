from typing import Literal

import torch
from torch import nn

from api.pneuma.inference.configs.config import ModelConfig, get_version_config
from api.pneuma.inference.models import utils
from api.pneuma.inference.models.attentions_v32 import (
    V32_FFN_CHANNELS,
    V33_FFN_CHANNELS,
    V33_LAYER_SCALE_INIT,
    V3Encoder,
)
from api.pneuma.inference.models.bigvgan import _BigVGANNSFBase
from api.pneuma.inference.models.cfm_v32 import V32LatentCFM
from api.pneuma.inference.models.flows_v33 import V33ResidualCouplingBlock
from api.pneuma.inference.models.models import LengthTensor, sample_prior
from api.pneuma.inference.models.stability import make_tensor_stable
from api.pneuma.inference.utils.types import TRAINING_SAMPLE_RATE
from api.pneuma.inference.utils.types.tensors import SSLFeatureTensor

V3_CHUNK_CONTEXT_FRAMES = 24
V32_LATENT_SCALE = 3.0
V32_CONTENT_BOTTLENECK_CHANNELS = 256
V3_F0_MIN = 50.0
V3_F0_MAX = 1100.0


def trim_inference_inputs(
    phone: SSLFeatureTensor,
    continuous_f0: torch.Tensor,
    phone_lengths: LengthTensor,
    version_label: str,
) -> tuple[SSLFeatureTensor, torch.Tensor, LengthTensor]:
    valid_length = min(
        phone.shape[1],
        continuous_f0.shape[1],
        int(phone_lengths.max().item()),
    )
    if valid_length <= 0:
        raise ValueError(f"{version_label} inference received an empty frame sequence.")
    return (
        phone[:, :valid_length, :],
        continuous_f0[:, :valid_length],
        phone_lengths.clamp(max=valid_length),
    )


def _build_speakerless_decoder(
    model: ModelConfig, *, is_half: bool
) -> _BigVGANNSFBase:
    return _BigVGANNSFBase(
        model.inter_channels,
        model.resblock,
        model.resblock_kernel_sizes,
        model.resblock_dilation_sizes,
        model.upsample_rates,
        model.upsample_initial_channel,
        model.upsample_kernel_sizes,
        sr=TRAINING_SAMPLE_RATE,
        is_half=is_half,
    )


class F0Conditioner(nn.Module):
    def __init__(self, hidden_channels: int) -> None:
        super().__init__()
        self.proj = nn.Sequential(
            nn.Linear(2, hidden_channels),
            nn.SiLU(),
            nn.Linear(hidden_channels, hidden_channels),
        )

    def forward(self, continuous_f0: torch.Tensor) -> torch.Tensor:
        voiced = continuous_f0 > 0.0
        log_f0_min = torch.tensor(V3_F0_MIN, device=continuous_f0.device).log()
        log_f0_range = torch.tensor(
            V3_F0_MAX / V3_F0_MIN,
            device=continuous_f0.device,
        ).log()
        log_f0 = torch.where(
            voiced,
            torch.log(continuous_f0.float().clamp_min(1.0)),
            torch.zeros_like(continuous_f0, dtype=torch.float32),
        )
        normalized_log_f0 = (log_f0 - log_f0_min) / log_f0_range.clamp_min(1e-6)
        normalized_log_f0 = normalized_log_f0.mul(2.0).sub(1.0).clamp(-1.0, 1.0)
        normalized_log_f0 = torch.where(
            voiced,
            normalized_log_f0,
            torch.zeros_like(normalized_log_f0),
        )
        features = torch.stack(
            [normalized_log_f0, voiced.to(dtype=normalized_log_f0.dtype)],
            dim=-1,
        )
        target_dtype: torch.dtype = next(self.proj.parameters()).dtype
        return self.proj(features.to(dtype=target_dtype)).to(dtype=continuous_f0.dtype)


class TextEncoderV3(nn.Module):
    def __init__(
        self,
        in_channels: int,
        out_channels: int,
        hidden_channels: int,
        n_heads: int,
        n_layers: int,
        kernel_size: int,
        *,
        variant: Literal["v3.2", "v3.3"],
    ) -> None:
        super().__init__()
        self.in_channels = in_channels
        self.out_channels = out_channels
        self.hidden_channels = hidden_channels
        self.variant = variant
        bottleneck = (
            V32_CONTENT_BOTTLENECK_CHANNELS if variant == "v3.2" else hidden_channels
        )
        self.emb_phone = nn.Sequential(
            nn.LayerNorm(in_channels),
            nn.Linear(in_channels, bottleneck),
            nn.SiLU(),
            nn.Linear(bottleneck, hidden_channels),
        )
        self.f0_conditioner = F0Conditioner(hidden_channels)
        self.activation = nn.SiLU()
        is_v33 = variant == "v3.3"
        self.encoder = V3Encoder(
            hidden_channels,
            n_heads,
            n_layers,
            kernel_size,
            ffn_channels=V33_FFN_CHANNELS if is_v33 else V32_FFN_CHANNELS,
            expanded_local=is_v33,
            layer_scale_init=V33_LAYER_SCALE_INIT if is_v33 else 1e-4,
            use_residual_scale=is_v33,
        )
        self.proj = nn.Conv1d(
            hidden_channels,
            out_channels * 2 if is_v33 else out_channels,
            1,
        )

    def encode_hidden(
        self,
        phone: SSLFeatureTensor,
        continuous_f0: torch.Tensor,
        lengths: LengthTensor,
        skip_head: torch.Tensor | None = None,
    ) -> tuple[torch.Tensor, torch.Tensor]:
        if phone.shape[-1] != self.in_channels:
            raise ValueError(
                f"Expected SSL feature dimension {self.in_channels}, "
                f"got {phone.shape[-1]}."
            )
        frame_count = min(phone.shape[1], continuous_f0.shape[1])
        if frame_count <= 0:
            raise ValueError(
                f"{self.variant.upper()} text encoder received an empty frame sequence."
            )
        phone = phone[:, :frame_count, :]
        continuous_f0 = continuous_f0[:, :frame_count]
        lengths = lengths.clamp(max=frame_count)
        x_phone = self.emb_phone(phone)
        f0_conditioning = self.f0_conditioner(continuous_f0).to(dtype=x_phone.dtype)
        x = self.activation(x_phone + f0_conditioning)
        x = torch.transpose(x, 1, -1)
        x_mask = torch.unsqueeze(utils.sequence_mask(lengths, x.size(2)), 1).to(x.dtype)
        x = self.encoder(x * x_mask, x_mask)
        if skip_head is not None:
            head = int(skip_head.item())
            x = x[:, :, head:]
            x_mask = x_mask[:, :, head:]
        return x, x_mask

    def forward_v32(
        self,
        phone: SSLFeatureTensor,
        continuous_f0: torch.Tensor,
        lengths: LengthTensor,
        skip_head: torch.Tensor | None = None,
    ) -> tuple[torch.Tensor, torch.Tensor]:
        x, x_mask = self.encode_hidden(phone, continuous_f0, lengths, skip_head)
        z = torch.tanh(self.proj(x)) * V32_LATENT_SCALE * x_mask
        return z, x_mask

    def forward_v33(
        self,
        phone: SSLFeatureTensor,
        continuous_f0: torch.Tensor,
        lengths: LengthTensor,
        skip_head: torch.Tensor | None = None,
    ) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
        x, x_mask = self.encode_hidden(phone, continuous_f0, lengths, skip_head)
        stats = self.proj(x) * x_mask
        m, logs = torch.split(stats, self.out_channels, dim=1)
        return m, logs, x_mask


class SynthesizerTrnBigVGANV32(nn.Module):
    ssl_dim = 1024

    def __init__(self, *, is_half: bool = False) -> None:
        super().__init__()
        model = get_version_config("v3.2").model
        if model.gin_channels is not None:
            raise ValueError("V3.2 is speakerless and requires gin_channels=None.")
        self.gin_channels = 0
        self.enc_p = TextEncoderV3(
            self.ssl_dim,
            model.inter_channels,
            model.hidden_channels,
            model.n_heads,
            model.n_layers,
            model.kernel_size,
            variant="v3.2",
        )
        self.dec = _build_speakerless_decoder(model, is_half=is_half)
        self.cfm = V32LatentCFM(model.inter_channels, model.n_heads, model.kernel_size)

    def remove_weight_norm(self) -> None:
        self.dec.remove_weight_norm()

    def infer(
        self,
        phone: SSLFeatureTensor,
        phone_lengths: LengthTensor,
        continuous_f0: torch.Tensor,
        skip_head: torch.Tensor | None = None,
        return_length: torch.Tensor | None = None,
        return_length2: torch.Tensor | None = None,
        numeric_stability_check: bool = False,
    ) -> tuple[torch.Tensor, torch.Tensor, tuple[torch.Tensor, torch.Tensor]]:
        phone, continuous_f0, phone_lengths = trim_inference_inputs(
            phone, continuous_f0, phone_lengths, "V3.2"
        )
        z_content, x_mask = self.enc_p.forward_v32(phone, continuous_f0, phone_lengths)
        if skip_head is not None and return_length is not None:
            frame_count = z_content.shape[-1]
            head = min(max(int(skip_head.item()), 0), frame_count)
            length = min(max(int(return_length.item()), 0), frame_count - head)
            if length <= 0:
                raise ValueError("V3.2 inference requested an empty chunk.")
            context_head = max(head - V3_CHUNK_CONTEXT_FRAMES, 0)
            context_tail = min(head + length + V3_CHUNK_CONTEXT_FRAMES, frame_count)
            dec_head = head - context_head
            z_content = z_content[:, :, context_head:context_tail]
            x_mask = x_mask[:, :, context_head:context_tail]
            continuous_f0 = continuous_f0[:, head : head + length]
        else:
            dec_head = 0
            length = z_content.shape[-1]
            continuous_f0 = continuous_f0[:, :length]
        z = self.cfm.sample(
            z_content,
            x_mask,
            numeric_stability_check=numeric_stability_check,
        )
        z = z[:, :, dec_head : dec_head + length]
        x_mask = x_mask[:, :, dec_head : dec_head + length]
        z_decode = z * x_mask
        if numeric_stability_check:
            z_decode = make_tensor_stable(z_decode)
        o = self.dec(z_decode, continuous_f0, n_res=return_length2)
        return o, x_mask, (z, z_content)


class SynthesizerTrnBigVGANV33(nn.Module):
    ssl_dim = 1024
    infer_noise_scale = 0.66666

    def __init__(self, *, is_half: bool = False) -> None:
        super().__init__()
        model = get_version_config("v3.3").model
        if model.gin_channels is not None:
            raise ValueError("V3.3 is speakerless and requires gin_channels=None.")
        self.gin_channels = 0
        self.enc_p = TextEncoderV3(
            self.ssl_dim,
            model.inter_channels,
            model.hidden_channels,
            model.n_heads,
            model.n_layers,
            model.kernel_size,
            variant="v3.3",
        )
        self.dec = _build_speakerless_decoder(model, is_half=is_half)
        self.flow = V33ResidualCouplingBlock(
            model.inter_channels,
            model.filter_channels,
            5,
            3,
        )

    def remove_weight_norm(self) -> None:
        self.dec.remove_weight_norm()
        self.flow.remove_weight_norm()

    def infer(
        self,
        phone: SSLFeatureTensor,
        phone_lengths: LengthTensor,
        continuous_f0: torch.Tensor,
        skip_head: torch.Tensor | None = None,
        return_length: torch.Tensor | None = None,
        return_length2: torch.Tensor | None = None,
    ) -> tuple[
        torch.Tensor,
        torch.Tensor,
        tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor],
    ]:
        phone, continuous_f0, phone_lengths = trim_inference_inputs(
            phone, continuous_f0, phone_lengths, "V3.3"
        )
        if skip_head is not None and return_length is not None:
            head = min(max(int(skip_head.item()), 0), phone.shape[1])
            length = min(max(int(return_length.item()), 0), phone.shape[1] - head)
            if length <= 0:
                raise ValueError("V3.3 inference requested an empty chunk.")
            flow_head = torch.tensor(
                max(head - V3_CHUNK_CONTEXT_FRAMES, 0),
                device=skip_head.device,
                dtype=skip_head.dtype,
            )
            dec_head = head - int(flow_head.item())
            m_p, logs_p, x_mask = self.enc_p.forward_v33(
                phone, continuous_f0, phone_lengths, flow_head
            )
            z_p = sample_prior(m_p, logs_p, x_mask, self.infer_noise_scale)
            z = self.flow(z_p, x_mask, reverse=True)
            z = z[:, :, dec_head : dec_head + length]
            x_mask = x_mask[:, :, dec_head : dec_head + length]
            continuous_f0 = continuous_f0[:, head : head + length]
        else:
            m_p, logs_p, x_mask = self.enc_p.forward_v33(
                phone, continuous_f0, phone_lengths
            )
            z_p = sample_prior(m_p, logs_p, x_mask, self.infer_noise_scale)
            z = self.flow(z_p, x_mask, reverse=True)
            continuous_f0 = continuous_f0[:, : z.shape[-1]]
        o = self.dec(z * x_mask, continuous_f0, n_res=return_length2)
        return o, x_mask, (z, z_p, m_p, logs_p)
