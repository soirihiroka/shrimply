from dataclasses import dataclass
from fractions import Fraction
import math
from pathlib import Path

import numpy as np
from numpy.typing import NDArray
from safetensors.torch import load_file
from scipy import signal
import torch
import torch.nn as nn
import torch.nn.functional as F

from api.tts.yukkuri.g2p import PhonemeEvent
from api.tts.yukkuri.phonetics import (
    ARTIC_FEATURES, CHARACTER_SAMPLE_RATES, CONSTRICTION_ZONES, N_TUBES, PHONEMES,
    SoundCharacter, VOICE_PRESETS, VoiceId, VoicePreset,
)

_HOP_MS = 5.0
_C_SOUND = 35_000.0  # cm/s in warm humid vocal-tract air
_LEAD_FRAMES = 4
_TRAIL_FRAMES = 10
_MIN_SPEED = Fraction(1, 4)
_MAX_SPEED = Fraction(5, 1)
_SPK_LEN_MIN = (12.0, 13.0, 16.8)
_SPK_LEN_MAX = (13.4, 14.4, 18.8)
WEIGHTS_PATH = Path(__file__).with_name("weights.safetensors")


@dataclass(frozen=True, slots=True)
class SynthesisParams:
    voice: VoiceId = "f1"
    character: SoundCharacter = "classic"
    speed_factor: Fraction = Fraction(1)
    duration: Fraction | None = None
    pitch: float = 1.0
    accent: float = 1.0
    timbre: float = 1.0
    breathiness: float = 0.03


def _apply_rope(x: torch.Tensor) -> torch.Tensor:
    n, d = x.shape[-2], x.shape[-1]
    pos = torch.arange(n, device=x.device, dtype=x.dtype)
    inv_freq = 1.0 / (1000.0 ** (torch.arange(0, d, 2, device=x.device, dtype=x.dtype) / d))
    ang = pos[:, None] * inv_freq[None, :]
    c, s = ang.cos()[None, None], ang.sin()[None, None]
    x1, x2 = x[..., 0::2], x[..., 1::2]
    out = torch.empty_like(x)
    out[..., 0::2] = x1 * c - x2 * s
    out[..., 1::2] = x1 * s + x2 * c
    return out


class PhonemeTransformerBlock(nn.Module):
    def __init__(self, d_model: int = 80, n_heads: int = 4) -> None:
        super().__init__()
        self.n_heads = n_heads
        self.head_dim = d_model // n_heads
        self.norm1 = nn.LayerNorm(d_model)
        self.qkv = nn.Linear(d_model, 3 * d_model)
        self.proj = nn.Linear(d_model, d_model)
        self.norm2 = nn.LayerNorm(d_model)
        self.ffn = nn.Sequential(
            nn.Linear(d_model, d_model * 2),
            nn.SiLU(),
            nn.Identity(),
            nn.Linear(d_model * 2, d_model),
        )

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        b, n, d = x.shape
        qkv = self.qkv(self.norm1(x)).view(b, n, 3, self.n_heads, self.head_dim).permute(2, 0, 3, 1, 4)
        q, k, v = _apply_rope(qkv[0]), _apply_rope(qkv[1]), qkv[2]
        out = F.scaled_dot_product_attention(q, k, v)
        x = x + self.proj(out.transpose(1, 2).contiguous().view(b, n, d))
        return x + self.ffn(self.norm2(x))


def kl_transfer_function(
    log_areas: torch.Tensor,
    tract_len_cm: torch.Tensor,
    r_glottis: torch.Tensor,
    r_lip: torch.Tensor,
    loss_dc: torch.Tensor,
    loss_hf: torch.Tensor,
    freqs_hz: torch.Tensor,
    sample_rate: int,
    start_section: int = 0,
) -> torch.Tensor:
    """Exact 18-section Kelly-Lochbaum 1D acoustic waveguide scattering transfer function."""
    r = torch.tanh(0.5 * (log_areas[..., 1:] - log_areas[..., :-1]))
    m = log_areas.shape[-1]
    dx = tract_len_cm / float(m)
    omega_sec = 2.0 * math.pi * freqs_hz * (dx / _C_SOUND)
    f_norm = freqs_hz / (sample_rate * 0.5)
    atten = torch.exp(-(loss_dc + loss_hf * torch.sqrt(f_norm.clamp_min(1e-6))))
    z_inv = atten * torch.exp(-1j * omega_sec)
    z_fwd = (1.0 / atten.clamp_min(0.2)) * torch.exp(1j * omega_sec)

    p_plus = z_fwd.to(torch.complex64)
    p_minus = r_lip.to(torch.complex64) * z_inv.to(torch.complex64)
    for k in range(m - 2, start_section - 1, -1):
        rk_r = r[..., k].unsqueeze(-1)
        inv_t = (1.0 / (1.0 + rk_r).clamp_min(1e-3)).to(torch.complex64)
        rk = rk_r.to(torch.complex64)
        p_plus, p_minus = inv_t * (p_plus + rk * p_minus) * z_fwd, inv_t * (rk * p_plus + p_minus) * z_inv

    rg = r_glottis.to(torch.complex64) if start_section == 0 else torch.tensor(0.35, dtype=torch.complex64, device=log_areas.device)
    denom = p_plus - rg * p_minus
    w = 2.0 * math.pi * freqs_hz / float(sample_rate)
    rad = (1.0 + r_lip) * (1.0 - torch.exp(-1j * w))
    return rad / (denom + 1e-5)


class ArticulatoryKLModel(nn.Module):
    """4-Layer RoPE Phoneme Transformer + Physics-Anchored 18-Section Kelly-Lochbaum Vocal-Tract Synthesizer."""

    def __init__(self, n_speakers: int = 3, d_ph: int = 80, hidden: int = 96) -> None:
        super().__init__()
        self.raw_len = nn.Parameter(torch.zeros(n_speakers))
        self.raw_rg = nn.Parameter(torch.zeros(n_speakers))
        self.raw_rl = nn.Parameter(torch.zeros(n_speakers))
        self.raw_ldc = nn.Parameter(torch.zeros(n_speakers))
        self.raw_lhf = nn.Parameter(torch.zeros(n_speakers))
        self.raw_tilt1 = nn.Parameter(torch.zeros(n_speakers))
        self.raw_tilt2 = nn.Parameter(torch.zeros(n_speakers))
        self.log_gpeak = nn.Parameter(torch.zeros(n_speakers))
        self.raw_gq = nn.Parameter(torch.zeros(n_speakers))
        self.log_cutoff = nn.Parameter(torch.zeros(n_speakers))
        self.raw_order = nn.Parameter(torch.zeros(n_speakers))
        self.raw_gphase = nn.Parameter(torch.zeros(n_speakers))
        self.log_master = nn.Parameter(torch.zeros(n_speakers))
        self.spk_emb = nn.Embedding(n_speakers, 12)

        self.ph_in = nn.Linear(20 + 12, d_ph)
        self.ph_blocks = nn.ModuleList([PhonemeTransformerBlock(d_ph, 4) for _ in range(4)])
        self.ph_norm = nn.LayerNorm(d_ph)
        self.ph_ctx_proj = nn.Linear(d_ph, 16)
        self.ph_dur_proj = nn.Linear(d_ph, 1)

        self.base_net = nn.Sequential(
            nn.Linear(16 + 12, hidden),
            nn.SiLU(),
            nn.Linear(hidden, hidden),
            nn.SiLU(),
            nn.Linear(hidden, N_TUBES + 10),
        )
        self.in_proj = nn.Conv1d(20 + 16 + 12, hidden, kernel_size=1)
        self.blocks = nn.ModuleList([
            nn.Sequential(
                nn.Conv1d(hidden, hidden, kernel_size=5, padding=2 * d, dilation=d),
                nn.SiLU(),
                nn.Conv1d(hidden, hidden, kernel_size=1),
            )
            for d in (1, 2, 4, 2)
        ])
        self.norms = nn.ModuleList([nn.GroupNorm(8, hidden) for _ in range(4)])
        self.out_proj = nn.Conv1d(hidden, N_TUBES + 13, kernel_size=1)

    @classmethod
    def load_default(cls) -> "ArticulatoryKLModel":
        model = cls()
        state = {k: v.float() if v.is_floating_point() else v for k, v in load_file(str(WEIGHTS_PATH)).items()}
        model.load_state_dict(state)
        model.eval()
        return model

    def encode_phonemes(self, ph_feat: torch.Tensor, spk_id: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor]:
        b, n, _ = ph_feat.shape
        se = self.spk_emb(spk_id).unsqueeze(1).expand(b, n, -1)
        h = self.ph_in(torch.cat([ph_feat, se], dim=-1))
        for blk in self.ph_blocks:
            h = blk(h)
        h = self.ph_norm(h)
        return torch.tanh(self.ph_ctx_proj(h)), 0.35 * torch.tanh(self.ph_dur_proj(h).squeeze(-1))

    def synthesize(
        self, feat: torch.Tensor, ph_ctx_frame: torch.Tensor, f0: torch.Tensor, spk_id: torch.Tensor,
        *, sample_rate: int, hop_samples: int, timbre: float, breathiness: float,
        loss_scale: float, noise_seed: int,
    ) -> torch.Tensor:
        b, t, _ = feat.shape
        s_len = t * hop_samples
        se = self.spk_emb(spk_id).unsqueeze(1).expand(b, t, -1)

        base = self.base_net(torch.cat([feat[..., :16], se], dim=-1))
        base_la = 2.6 * torch.tanh(base[..., :N_TUBES] / 2.6)

        x = self.in_proj(torch.cat([feat, ph_ctx_frame, se], dim=-1).transpose(1, 2))
        for blk, nrm in zip(self.blocks, self.norms, strict=True):
            x = x + blk(F.silu(nrm(x)))
        dyn = self.out_proj(F.silu(x)).transpose(1, 2)

        log_areas = 2.6 * torch.tanh((base_la + 0.45 * torch.tanh(dyn[..., :N_TUBES])) / 2.6)
        is_vowel = feat[..., 0].clamp(0.0, 1.0)
        is_speech = (is_vowel + feat[..., 5]).clamp(0.0, 1.0)
        is_stop = feat[..., 7].clamp(0.0, 1.0)
        is_fric = feat[..., 8].clamp(0.0, 1.0)
        is_affr = feat[..., 9].clamp(0.0, 1.0)
        is_nasal = feat[..., 10].clamp(0.0, 1.0)
        voiced_feat = feat[..., 13].clamp(0.0, 1.0)
        is_sib = feat[..., 14].clamp(0.0, 1.0)
        is_asp_c = feat[..., 15].clamp(0.0, 1.0)
        phase = feat[..., 19]
        is_closure = (-phase).clamp(0.0, 1.0)
        is_release = phase.clamp(0.0, 1.0)

        is_tap = (feat[..., 11] * is_asp_c * is_closure).clamp(0.0, 1.0)
        v_gate = is_speech * (voiced_feat * (1.0 - 0.62 * is_closure * is_stop) * (1.0 - 0.45 * is_tap))
        v_amp = F.softplus(dyn[..., 18] + 0.4) * v_gate
        tilt_mod = 0.50 * torch.tanh(dyn[..., 19])

        asp_allow = is_speech * (
            is_vowel * (1.0 - voiced_feat)
            + is_fric * (1.0 - is_sib) * (1.0 - voiced_feat)
            + is_stop * is_release * (1.0 - voiced_feat)
        ).clamp(0.0, 1.0)
        asp_base = F.softplus(dyn[..., 20] - 1.5) * 0.048 * asp_allow
        asp_amp = is_speech * (asp_base + breathiness * 0.020 * voiced_feat) * (1.0 - 0.95 * is_closure * (1.0 - voiced_feat))

        fric_gate = is_speech * (is_fric + (is_stop + is_affr) * is_release).clamp(0.0, 1.0)
        fric_amp = F.softplus(dyn[..., 21] - 0.4) * 0.075 * fric_gate

        nas_mix = is_nasal * torch.sigmoid(base[..., 18] + 0.5 * torch.tanh(dyn[..., 22]) + 1.0)
        nas_zero = 750.0 + 2450.0 * torch.sigmoid(base[..., 19])
        zone_w = F.softmax(base[..., 20:26] + 0.6 * torch.tanh(dyn[..., 23:29]), dim=-1)
        fric_hp = 500.0 + 4800.0 * torch.sigmoid(base[..., 26] + 0.4 * torch.tanh(dyn[..., 29]))
        fric_lp = 2800.0 + 5000.0 * torch.sigmoid(base[..., 27] + 0.4 * torch.tanh(dyn[..., 30]))

        l_min = torch.tensor(_SPK_LEN_MIN, device=feat.device, dtype=torch.float32)[spk_id]
        l_max = torch.tensor(_SPK_LEN_MAX, device=feat.device, dtype=torch.float32)[spk_id]
        l_cm = ((l_min + (l_max - l_min) * torch.sigmoid(self.raw_len[spk_id])) / timbre).clamp(8.5, 25.0).view(b, 1, 1)
        rg = (0.60 + 0.35 * torch.sigmoid(self.raw_rg[spk_id])).view(b, 1, 1)
        rl = (-0.68 - 0.26 * torch.sigmoid(self.raw_rl[spk_id])).view(b, 1, 1)
        ldc = ((0.004 + 0.042 * torch.sigmoid(self.raw_ldc[spk_id])) * loss_scale).view(b, 1, 1)
        lhf = ((0.008 + 0.072 * torch.sigmoid(self.raw_lhf[spk_id])) * loss_scale).view(b, 1, 1)
        t1 = F.softplus(self.raw_tilt1[spk_id]).view(b, 1, 1)
        t2 = F.softplus(self.raw_tilt2[spk_id]).view(b, 1, 1)
        gp = torch.exp(self.log_gpeak[spk_id]).clamp(80.0, 900.0).view(b, 1, 1)
        gq = F.softplus(self.raw_gq[spk_id]).clamp(0.35, 3.5).view(b, 1, 1)
        fc = torch.exp(self.log_cutoff[spk_id]).clamp(2600.0, 7800.0).view(b, 1, 1)
        ord_ = F.softplus(self.raw_order[spk_id]).clamp(1.2, 8.0).view(b, 1, 1)
        g_phase_s = (1.2 * torch.sigmoid(self.raw_gphase[spk_id])).view(b, 1, 1)

        # Natural human voices use mixed-band glottal excitation (harmonic below ~2 kHz, pitch-synchronous
        # glottal turbulence above ~2.2 kHz); robotic presets (loss_scale < 0.8) stay purely periodic.
        ap_max = 0.76 if loss_scale >= 0.8 else 0.0

        def glottal_mag(f_hz: torch.Tensor, f0_hz: torch.Tensor, t2_eff: torch.Tensor) -> torch.Tensor:
            f_c = f_hz.clamp(40.0, sample_rate * 0.49)
            fn = f_c / f0_hz.clamp_min(40.0)
            ratio = f_c / gp
            g_form = torch.sqrt(1.0 + (0.65 * ratio) ** 2) / torch.sqrt((1.0 - ratio * ratio) ** 2 + (ratio / gq) ** 2 + 1e-4)
            lp_warm = 1.0 / torch.sqrt(1.0 + (f_c / 4800.0) ** 4)
            return (
                g_form * lp_warm * torch.pow(fn.clamp_min(1.0), -t1) * torch.exp(-t2_eff * f_c / 4000.0)
                / torch.sqrt(1.0 + torch.pow((f_c / fc).clamp_min(1e-4), 2.0 * ord_))
            )

        def nasal_mod(f_hz: torch.Tensor, nz: torch.Tensor, nm_in: torch.Tensor) -> torch.Tensor:
            rz = f_hz / nz
            rm = f_hz / 285.0
            zero_mag = torch.sqrt((1.0 - rz * rz) ** 2 + (rz / 1.8) ** 2 + 0.04)
            pole_mag = torch.sqrt((1.0 - rm * rm) ** 2 + (rm / 2.0) ** 2 + 0.35)
            nas_resp = (0.72 * zero_mag / pole_mag).clamp(0.15, 2.2) * torch.exp(-0.28 * f_hz / 4000.0)
            return (1.0 - nm_in) + nm_in * nas_resp

        k_harm = 56 if sample_rate <= 16_000 else 72
        k_idx = torch.arange(1, k_harm + 1, device=feat.device, dtype=torch.float32).view(1, 1, k_harm)
        harm_f = f0.unsqueeze(-1) * k_idx
        valid = (harm_f < (sample_rate * 0.485)).float()
        h_v = kl_transfer_function(log_areas, l_cm, rg, rl, ldc, lhf, harm_f.clamp_max(sample_rate * 0.49), sample_rate)

        eff_t2 = (t2 + tilt_mod.unsqueeze(-1)).clamp_min(0.0)
        g_spec = glottal_mag(harm_f, f0.unsqueeze(-1), eff_t2)
        g_ang = -g_phase_s * torch.atan(harm_f / (gp * 2.5))
        h_v = h_v * torch.complex(torch.cos(g_ang), torch.sin(g_ang))
        nas_h = nasal_mod(harm_f, nas_zero.unsqueeze(-1), nas_mix.unsqueeze(-1))

        ap_h = ap_max * torch.sigmoid((harm_f - 2250.0) / 520.0)
        per_h = torch.sqrt((1.0 - ap_h * ap_h).clamp_min(0.04))
        scale = g_spec * valid * nas_h * per_h * v_amp.unsqueeze(-1)
        re_f = (h_v.real * scale).transpose(1, 2)
        im_f = (h_v.imag * scale).transpose(1, 2)
        f0_s = F.interpolate(f0.unsqueeze(1), size=s_len, mode="linear", align_corners=False).squeeze(1)
        phi = torch.remainder(torch.cumsum(2.0 * math.pi * f0_s.double() / float(sample_rate), dim=-1), 2.0 * math.pi).float()
        k_vec = k_idx.transpose(1, 2)
        voiced = torch.empty((b, s_len), device=feat.device, dtype=torch.float32)
        chunk_frames = max(64, 65_536 // max(1, hop_samples))
        for f_start in range(0, t, chunk_frames):
            f_end = min(t, f_start + chunk_frames)
            s_start, s_end = f_start * hop_samples, f_end * hop_samples
            c_len = s_end - s_start
            re_c = F.interpolate(re_f[..., f_start:f_end], size=c_len, mode="linear", align_corners=False)
            im_c = F.interpolate(im_f[..., f_start:f_end], size=c_len, mode="linear", align_corners=False)
            k_phi = k_vec * phi[:, s_start:s_end].unsqueeze(1)
            voiced[:, s_start:s_end] = (re_c * torch.cos(k_phi) - im_c * torch.sin(k_phi)).sum(dim=1)

        n_fft = 256 if sample_rate <= 16_000 else 384
        stft_hop = n_fft // 4
        n_bins = n_fft // 2 + 1
        win = torch.hann_window(n_fft, device=feat.device)
        gen = torch.Generator(device=feat.device).manual_seed(noise_seed)
        noise = torch.randn((b, s_len), generator=gen, device=feat.device)
        n_spec = torch.stft(noise, n_fft=n_fft, hop_length=stft_hop, window=win, return_complex=True)
        ts = n_spec.shape[-1]

        la_s = F.interpolate(log_areas.transpose(1, 2), size=ts, mode="linear", align_corners=False).transpose(1, 2)
        scalars_s = F.interpolate(
            torch.stack([asp_amp, fric_amp, fric_hp, fric_lp, v_amp, f0, nas_zero, nas_mix, tilt_mod], dim=1),
            size=ts, mode="linear", align_corners=False,
        )
        asp_s, fric_s = scalars_s[:, 0], scalars_s[:, 1]
        hp_s, lp_s = scalars_s[:, 2].unsqueeze(-1), scalars_s[:, 3].unsqueeze(-1)
        vamp_s, f0_ts = scalars_s[:, 4].unsqueeze(-1), scalars_s[:, 5].unsqueeze(-1)
        nz_ts, nm_ts, tm_ts = scalars_s[:, 6].unsqueeze(-1), scalars_s[:, 7].unsqueeze(-1), scalars_s[:, 8].unsqueeze(-1)
        zw_s = F.interpolate(zone_w.transpose(1, 2), size=ts, mode="linear", align_corners=False).transpose(1, 2)

        fft_f = torch.linspace(0.0, sample_rate * 0.5, n_bins, device=feat.device).view(1, 1, n_bins).expand(b, ts, n_bins)
        h_asp_raw = kl_transfer_function(la_s, l_cm, rg, rl, ldc, lhf, fft_f.clamp_min(20.0), sample_rate, start_section=0)
        asp_lp = 1.0 / torch.sqrt(1.0 + (fft_f / 2600.0) ** 2)
        h_asp = (h_asp_raw * asp_lp) / (torch.sqrt(torch.mean(torch.abs(h_asp_raw * asp_lp) ** 2, dim=-1, keepdim=True)) + 1e-4)
        h_fric = torch.zeros_like(h_asp)
        for zi, sec in enumerate(CONSTRICTION_ZONES):
            hz = h_asp_raw if sec == 0 else kl_transfer_function(la_s, l_cm, rg, rl, ldc, lhf, fft_f.clamp_min(20.0), sample_rate, start_section=sec)
            hz_norm = hz / (torch.sqrt(torch.mean(torch.abs(hz) ** 2, dim=-1, keepdim=True)) + 1e-4)
            h_fric = h_fric + zw_s[..., zi : zi + 1] * hz_norm
        f_band = torch.sigmoid((fft_f - hp_s) / 280.0) * torch.sigmoid((lp_s - fft_f) / 380.0)
        tot_spec = n_spec * (3.5 * (h_asp * asp_s.unsqueeze(-1) + h_fric * f_band * fric_s.unsqueeze(-1))).transpose(1, 2)
        if ap_max > 0.0:
            # Pitch-synchronously modulated glottal turbulence with exact Parseval harmonic-to-noise energy match.
            n_spec_ps = torch.stft(noise * (1.0 + 0.45 * torch.cos(phi)), n_fft=n_fft, hop_length=stft_hop, window=win, return_complex=True)
            gs_f = glottal_mag(fft_f, f0_ts, (t2 + tm_ts).clamp_min(0.0))
            nm_f = nasal_mod(fft_f, nz_ts, nm_ts)
            ap_f = ap_max * torch.sigmoid((fft_f - 2250.0) / 520.0)
            parseval = torch.sqrt(float(sample_rate) / (4.0 * f0_ts.clamp(50.0, 500.0))) * 0.88
            tot_spec = tot_spec + n_spec_ps * (h_asp_raw * (gs_f * nm_f * ap_f * vamp_s * parseval)).transpose(1, 2)
        noise_w = torch.istft(tot_spec, n_fft=n_fft, hop_length=stft_hop, window=win, length=s_len)

        mg = torch.exp(self.log_master[spk_id]).view(b, 1)
        return mg * (voiced + noise_w)


def _artic_endpoints(ev: PhonemeEvent) -> tuple[NDArray[np.float32], NDArray[np.float32]]:
    spec = PHONEMES[ev.symbol]
    if spec.kind == "diphthong" and spec.glide_pair is not None:
        af0 = np.asarray(ARTIC_FEATURES[spec.glide_pair[0]], dtype=np.float32).copy()
        af1 = np.asarray(ARTIC_FEATURES[spec.glide_pair[1]], dtype=np.float32).copy()
    else:
        af0 = af1 = np.asarray(ARTIC_FEATURES.get(ev.symbol, ARTIC_FEATURES["_"]), dtype=np.float32).copy()
    if ev.devoiced:
        af0[13] = 0.0
        af1[13] = 0.0
    if ev.aspiration_scale > 1.25:
        af0[15] = min(1.0, float(af0[15]) + 0.7)
        af1[15] = min(1.0, float(af1[15]) + 0.7)
    return af0, af1


def _build_phoneme_tensor(events: list[PhonemeEvent]) -> torch.Tensor:
    ph = np.zeros((len(events), 20), dtype=np.float32)
    for i, ev in enumerate(events):
        af0, af1 = _artic_endpoints(ev)
        ph[i, :16] = af0 if af0 is af1 else 0.5 * (af0 + af1)
        ph[i, 16] = 1.0 if ev.geminate else 0.0
        ph[i, 17] = ev.phrase_pos
        ph[i, 18] = ev.pitch_st / 10.0
        ph[i, 19] = 1.0 if ev.phrase_final else 0.0
    return torch.from_numpy(ph)


def _segment_frames(events: list[PhonemeEvent], dur_log_scale: NDArray[np.float32]) -> list[int]:
    out: list[int] = []
    for ev, dl in zip(events, dur_log_scale, strict=True):
        spec = PHONEMES[ev.symbol]
        d = ev.duration_ms * (1.28 if ev.phrase_final and spec.kind in ("vowel", "diphthong", "nasal") else 1.0)
        if spec.kind != "pause":
            d *= math.exp(float(np.clip(dl, -0.35, 0.35)))
        out.append(max(3, round(d / _HOP_MS)))
    return out


def _build_articulatory_inputs(
    events: list[PhonemeEvent], seg_frames: list[int], ph_ctx: NDArray[np.float32],
) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]:
    total_frames = _LEAD_FRAMES + sum(seg_frames) + _TRAIL_FRAMES
    feats = np.zeros((total_frames, 20), dtype=np.float32)
    ctx_frames = np.zeros((total_frames, 16), dtype=np.float32)
    pitch_st = np.zeros(total_frames, dtype=np.float32)
    has_pitch = np.zeros(total_frames, dtype=np.bool_)

    cursor = _LEAD_FRAMES
    for ev, nf, ctx_vec in zip(events, seg_frames, ph_ctx, strict=True):
        spec = PHONEMES[ev.symbol]
        if spec.kind == "pause":
            cursor += nf
            continue
        p0 = ev.pitch_st - 2.6 * ev.phrase_pos
        p1 = (ev.pitch_end_st if ev.pitch_end_st is not None else ev.pitch_st) - 2.6 * ev.phrase_pos
        pm = (ev.pitch_mid_st - 2.6 * ev.phrase_pos) if ev.pitch_mid_st is not None else 0.5 * (p0 + p1)
        if ev.question_rise:
            p1 += 4.2

        af0, af1 = _artic_endpoints(ev)
        log_dur = math.log(max(1.0, float(nf)) / 15.0)
        gem_flag = 1.0 if ev.geminate else 0.0
        is_diph = af0 is not af1
        stop_split = int(nf * (0.76 if ev.geminate else 0.62)) if spec.kind == "stop" else 0
        affr_split = int(nf * (0.60 if ev.geminate else 0.38)) if spec.kind == "affricate" else 0
        ctx_frames[cursor : cursor + nf] = ctx_vec
        for k in range(nf):
            t = k / max(1, nf - 1)
            fidx = cursor + k
            if is_diph:
                tg = min(1.0, max(0.0, (t - 0.25) / 0.65))
                af = (1.0 - tg) * af0 + tg * af1
            else:
                af = af0
            phase = 0.0
            if spec.kind == "stop":
                phase = -1.0 if k < stop_split else 1.0
            elif spec.kind == "affricate":
                phase = -1.0 if k < affr_split else 1.0
            elif ev.symbol == "ɾ":
                phase = -1.0 if 0.3 <= t <= 0.7 else 0.0
            feats[fidx, :16] = af
            feats[fidx, 16] = t
            feats[fidx, 17] = gem_flag
            feats[fidx, 18] = log_dur
            feats[fidx, 19] = phase
            pitch_st[fidx] = (1 - t) * (1 - t) * p0 + 2 * (1 - t) * t * pm + t * t * p1
            has_pitch[fidx] = spec.voiced and not ev.devoiced
        cursor += nf

    return torch.from_numpy(feats), torch.from_numpy(ctx_frames), torch.from_numpy(pitch_st), torch.from_numpy(has_pitch)


def _compute_f0_track(pitch_st: torch.Tensor, has_pitch: torch.Tensor, preset: VoicePreset, params: SynthesisParams, sample_rate: int, seed: int) -> torch.Tensor:
    n_frames = pitch_st.shape[0]
    voiced_idx = torch.nonzero(has_pitch, as_tuple=False).squeeze(-1)
    base_f0 = max(45.0, min(650.0, preset.base_f0 * params.pitch))
    eff_accent = params.accent * preset.accent_scale
    if voiced_idx.numel() == 0:
        return torch.full((n_frames,), base_f0, dtype=torch.float32)

    raw_st = pitch_st[voiced_idx]
    scaled_st = (raw_st - float(raw_st.mean().item())) * eff_accent
    f0_v = torch.clamp(base_f0 * torch.pow(2.0, scaled_st / 12.0), 45.0, 750.0)
    periods = np.interp(np.arange(n_frames, dtype=np.float64), voiced_idx.numpy().astype(np.float64), (float(sample_rate) / f0_v).numpy())
    if n_frames >= 7:
        k = np.array([0.06, 0.13, 0.20, 0.22, 0.20, 0.13, 0.06], dtype=np.float64)
        periods = np.convolve(np.pad(periods, 3, mode="edge"), k, mode="valid")
    f0 = (float(sample_rate) / periods).astype(np.float32)
    if eff_accent > 0.05:
        t_sec = np.arange(n_frames, dtype=np.float32) * (_HOP_MS / 1000.0)
        rng = np.random.default_rng(seed)
        jit = rng.normal(0.0, 0.0038, size=n_frames).astype(np.float32)
        if n_frames >= 3:
            jit = np.convolve(np.pad(jit, 1, mode="edge"), np.array([0.25, 0.5, 0.25], dtype=np.float32), mode="valid")
        f0 = f0 * (1.0 + 0.0030 * np.sin(2.0 * math.pi * 4.7 * t_sec) + jit)
    return torch.from_numpy(f0)


def _peak_limit(samples: NDArray[np.float64], sample_rate: int) -> NDArray[np.float64]:
    abs_s = np.abs(samples)
    if float(np.max(abs_s)) < 1e-8:
        return samples
    p98 = float(np.percentile(abs_s, 98))
    active = samples[abs_s > 0.06 * p98]
    active_rms = float(np.sqrt(np.mean(active * active))) if active.size > 0 else float(np.sqrt(np.mean(samples * samples)))
    y = samples * (0.22 / max(active_rms, 1e-6))
    rel = math.exp(-1.0 / max(1.0, sample_rate * 0.030))
    env = np.empty_like(y)
    e = 0.0
    for i, a in enumerate(np.abs(y).tolist()):
        e = a if a > e else (rel * e + (1.0 - rel) * a)
        env[i] = e
    return y * np.where(env > 0.86, 0.86 / np.maximum(env, 1e-9), 1.0)


@torch.inference_mode()
def synthesize_events(
    model: ArticulatoryKLModel, events: list[PhonemeEvent], params: SynthesisParams,
) -> tuple[NDArray[np.float32], int, Fraction]:
    if not any(PHONEMES[ev.symbol].kind != "pause" for ev in events):
        raise ValueError("Input text produced no speakable phonemes")
    preset = VOICE_PRESETS[params.voice]
    sample_rate, retro_cutoff = CHARACTER_SAMPLE_RATES[params.character]
    spk_t = torch.tensor([preset.speaker_id], dtype=torch.long)

    ph_tensor = _build_phoneme_tensor(events).unsqueeze(0)
    ph_ctx_t, dur_log_t = model.encode_phonemes(ph_tensor, spk_t)
    seg_frames = _segment_frames(events, dur_log_t.squeeze(0).cpu().numpy())
    natural_frames = _LEAD_FRAMES + sum(seg_frames) + _TRAIL_FRAMES
    natural_samples = round(natural_frames * sample_rate * (_HOP_MS / 1000.0))

    if params.duration is not None:
        if params.duration <= 0:
            raise ValueError("Target duration must be positive")
        eff_frac = max(_MIN_SPEED, min(_MAX_SPEED, Fraction(natural_samples, sample_rate) / params.duration))
    else:
        if params.speed_factor <= 0:
            raise ValueError("Speed factor must be positive")
        eff_frac = max(_MIN_SPEED, min(_MAX_SPEED, params.speed_factor))

    fsc = preset.fsc_ratio
    hop_samples = max(16, round(sample_rate * (_HOP_MS / 1000.0) / (float(eff_frac) / fsc)))
    feats, ctx_frames, pitch_st, has_pitch = _build_articulatory_inputs(events, seg_frames, ph_ctx_t.squeeze(0).cpu().numpy())
    seed = sum((i + 1) * ord(ev.symbol[0]) for i, ev in enumerate(events)) & 0x7FFFFFFF
    f0 = _compute_f0_track(pitch_st, has_pitch, preset, params, sample_rate, seed)

    wav = model.synthesize(
        feats.unsqueeze(0), ctx_frames.unsqueeze(0), f0.unsqueeze(0), spk_t,
        sample_rate=sample_rate, hop_samples=hop_samples,
        timbre=params.timbre * preset.timbre_scale, breathiness=params.breathiness,
        loss_scale=preset.loss_scale, noise_seed=seed,
    )
    mixed = wav.squeeze(0).cpu().numpy().astype(np.float64)

    sos_hp = signal.butter(2, 45.0 / (sample_rate * 0.5), btype="high", output="sos")
    mixed = np.asarray(signal.sosfilt(sos_hp, mixed), dtype=np.float64)

    if abs(fsc - 1.0) > 1e-3:
        up, down = 100, max(50, round(100 * fsc))
        mixed = np.asarray(signal.resample_poly(mixed, up, down), dtype=np.float64)

    if retro_cutoff is not None:
        sos_ret = signal.butter(6, retro_cutoff / (sample_rate * 0.5), btype="low", output="sos")
        mixed = np.asarray(signal.sosfilt(sos_ret, mixed), dtype=np.float64)

    limited = _peak_limit(mixed, sample_rate)
    realized_speed = Fraction(natural_samples, max(1, len(limited)))
    return limited.astype(np.float32), sample_rate, realized_speed
