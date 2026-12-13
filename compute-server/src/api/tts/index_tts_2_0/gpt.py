from dataclasses import dataclass
import math

import torch
from torch import Tensor, nn
from torch.nn import functional as F
from transformers import GPT2Config, GPT2Model, GPT2PreTrainedModel, LogitsProcessorList, TypicalLogitsWarper
from transformers.cache_utils import Cache
from transformers.generation import GenerationMixin
from transformers.modeling_outputs import CausalLMOutputWithCrossAttentions

from api.gpu import generate_token_ids
from api.nn import sequence_mask

type GenerationArgument = Tensor | Cache | bool | int | None


@dataclass(frozen=True)
class ConditioningConfig:
    output_size: int
    linear_units: int
    attention_heads: int
    num_blocks: int
    input_layer: str
    perceiver_multiplier: int


@dataclass(frozen=True)
class GenerationOptions:
    do_sample: bool
    top_p: float
    top_k: int
    temperature: float
    length_penalty: float
    num_beams: int
    repetition_penalty: float
    maximum_tokens: int
    typical_sampling: bool = False
    typical_mass: float = 0.9


class RelPositionalEncoding(nn.Module):
    pe: Tensor

    def __init__(self, dim: int, dropout: float, max_len: int = 5_000) -> None:
        super().__init__()
        self.xscale = math.sqrt(dim)
        self.dropout = nn.Dropout(dropout)
        self.max_len = max_len
        pe = torch.zeros(max_len, dim)
        pos = torch.arange(max_len).unsqueeze(1)
        div = torch.exp(torch.arange(0, dim, 2) * -(math.log(10_000.0) / dim))
        pe[:, 0::2], pe[:, 1::2] = torch.sin(pos * div), torch.cos(pos * div)
        self.register_buffer("pe", pe.unsqueeze(0))

    def forward(self, x: Tensor) -> tuple[Tensor, Tensor]:
        if x.shape[1] >= self.max_len:
            raise ValueError("Conformer input exceeds its positional encoding")
        return self.dropout(x * self.xscale), self.dropout(self.pe[:, : x.shape[1]].to(x.device))


class Conv2dSubsampling2(nn.Module):
    def __init__(self, in_dim: int, out_dim: int, dropout: float) -> None:
        super().__init__()
        self.conv = nn.Sequential(nn.Conv2d(1, out_dim, 3, 2), nn.ReLU())
        self.out = nn.Sequential(nn.Linear(out_dim * ((in_dim - 1) // 2), out_dim))
        self.pos_enc = RelPositionalEncoding(out_dim, dropout)

    def forward(self, x: Tensor, mask: Tensor) -> tuple[Tensor, Tensor, Tensor]:
        y = self.conv(x.unsqueeze(1))
        b, c, t, f = y.shape
        enc, pos = self.pos_enc(self.out(y.transpose(1, 2).contiguous().view(b, t, c * f)))
        return enc, pos, mask[:, :, 2::2]


class RelPositionMultiHeadedAttention(nn.Module):
    def __init__(self, heads: int, features: int, dropout: float) -> None:
        super().__init__()
        if features % heads:
            raise ValueError("Conformer features must be divisible by attention heads")
        self.h, self.d_k = heads, features // heads
        self.linear_q = nn.Linear(features, features)
        self.linear_k = nn.Linear(features, features)
        self.linear_v = nn.Linear(features, features)
        self.linear_out = nn.Linear(features, features)
        self.linear_pos = nn.Linear(features, features, bias=False)
        self.dropout = nn.Dropout(dropout)
        self.pos_bias_u = nn.Parameter(torch.empty(heads, self.d_k))
        self.pos_bias_v = nn.Parameter(torch.empty(heads, self.d_k))
        nn.init.xavier_uniform_(self.pos_bias_u)
        nn.init.xavier_uniform_(self.pos_bias_v)

    def _proj(self, x: Tensor, layer: nn.Linear) -> Tensor:
        return layer(x).view(x.shape[0], -1, self.h, self.d_k).transpose(1, 2)

    def forward(self, q: Tensor, k: Tensor, v: Tensor, mask: Tensor, pos: Tensor) -> Tensor:
        pq = self._proj(q, self.linear_q).transpose(1, 2)
        pk, pv, pp = self._proj(k, self.linear_k), self._proj(v, self.linear_v), self._proj(pos, self.linear_pos)
        scores = (
            torch.matmul((pq + self.pos_bias_u).transpose(1, 2), pk.transpose(-2, -1))
            + torch.matmul((pq + self.pos_bias_v).transpose(1, 2), pp.transpose(-2, -1))
        ) / math.sqrt(self.d_k)
        invalid = ~mask.unsqueeze(1)[:, :, :, : scores.shape[-1]]
        weights = self.dropout(torch.softmax(scores.masked_fill(invalid, -torch.inf), dim=-1).masked_fill(invalid, 0.0))
        out = torch.matmul(weights, pv)
        return self.linear_out(out.transpose(1, 2).contiguous().view(out.shape[0], -1, self.h * self.d_k))


class PositionwiseFeedForward(nn.Module):
    def __init__(self, features: int, hidden: int, dropout: float) -> None:
        super().__init__()
        self.w_1 = nn.Linear(features, hidden)
        self.activation = nn.SiLU()
        self.dropout = nn.Dropout(dropout)
        self.w_2 = nn.Linear(hidden, features)

    def forward(self, x: Tensor) -> Tensor:
        return self.w_2(self.dropout(self.activation(self.w_1(x))))


class ConvolutionModule(nn.Module):
    def __init__(self, channels: int, kernel_size: int = 15) -> None:
        super().__init__()
        self.pointwise_conv1 = nn.Conv1d(channels, 2 * channels, 1)
        self.depthwise_conv = nn.Conv1d(channels, channels, kernel_size, padding=(kernel_size - 1) // 2, groups=channels)
        self.norm = nn.LayerNorm(channels)
        self.pointwise_conv2 = nn.Conv1d(channels, channels, 1)
        self.activation = nn.SiLU()

    def forward(self, x: Tensor, mask: Tensor) -> Tensor:
        y = x.transpose(1, 2).masked_fill(~mask, 0.0)
        y = self.depthwise_conv(F.glu(self.pointwise_conv1(y), dim=1)).transpose(1, 2)
        y = self.pointwise_conv2(self.activation(self.norm(y)).transpose(1, 2))
        return y.masked_fill(~mask, 0.0).transpose(1, 2)


class ConformerEncoderLayer(nn.Module):
    def __init__(self, size: int, heads: int, linear_units: int, dropout: float) -> None:
        super().__init__()
        self.self_attn = RelPositionMultiHeadedAttention(heads, size, dropout)
        self.feed_forward = PositionwiseFeedForward(size, linear_units, dropout)
        self.conv_module = ConvolutionModule(size)
        self.norm_ff = nn.LayerNorm(size, eps=1e-5)
        self.norm_mha = nn.LayerNorm(size, eps=1e-5)
        self.norm_conv = nn.LayerNorm(size, eps=1e-5)
        self.norm_final = nn.LayerNorm(size, eps=1e-5)
        self.dropout = nn.Dropout(dropout)
        self.concat_linear = nn.Identity()

    def forward(self, x: Tensor, mask: Tensor, pos: Tensor) -> Tensor:
        norm = self.norm_mha(x)
        x = x + self.dropout(self.self_attn(norm, norm, norm, mask, pos))
        x = x + self.dropout(self.conv_module(self.norm_conv(x), mask))
        x = x + self.dropout(self.feed_forward(self.norm_ff(x)))
        return self.norm_final(x)


class ConformerEncoder(nn.Module):
    def __init__(self, in_size: int, cfg: ConditioningConfig) -> None:
        super().__init__()
        if cfg.input_layer != "conv2d2":
            raise ValueError("IndexTTS 2 requires the conv2d2 Conformer input")
        self.embed = Conv2dSubsampling2(in_size, cfg.output_size, 0.0)
        self.after_norm = nn.LayerNorm(cfg.output_size, eps=1e-5)
        self.encoders = nn.ModuleList(
            ConformerEncoderLayer(cfg.output_size, cfg.attention_heads, cfg.linear_units, 0.0)
            for _ in range(cfg.num_blocks)
        )

    def forward(self, inputs: Tensor, lengths: Tensor) -> tuple[Tensor, Tensor]:
        mask = sequence_mask(lengths, inputs.shape[1]).unsqueeze(1)
        x, pos, mask = self.embed(inputs, mask)
        for layer in self.encoders:
            x = layer(x, mask, pos)
        return self.after_norm(x), mask


class PerceiverRMSNorm(nn.Module):
    def __init__(self, dim: int) -> None:
        super().__init__()
        self.scale = dim**0.5
        self.gamma = nn.Parameter(torch.ones(dim))

    def forward(self, x: Tensor) -> Tensor:
        return F.normalize(x, dim=-1) * self.scale * self.gamma


class GEGLU(nn.Module):
    def forward(self, x: Tensor) -> Tensor:
        v, g = x.chunk(2, dim=-1)
        return F.gelu(g) * v


class PerceiverAttention(nn.Module):
    def __init__(self, dim: int, heads: int, head_dim: int = 64) -> None:
        super().__init__()
        self.heads, self.head_dim = heads, head_dim
        inner = heads * head_dim
        self.to_q = nn.Linear(dim, inner, bias=False)
        self.to_kv = nn.Linear(dim, inner * 2, bias=False)
        self.to_out = nn.Linear(inner, dim, bias=False)

    def _split(self, x: Tensor) -> Tensor:
        return x.reshape(x.shape[0], x.shape[1], self.heads, self.head_dim).transpose(1, 2)

    def forward(self, x: Tensor, context: Tensor, mask: Tensor | None) -> Tensor:
        q = self._split(self.to_q(x))
        k, v = (self._split(t) for t in self.to_kv(torch.cat((x, context), dim=-2)).chunk(2, dim=-1))
        sim = torch.einsum("bhid,bhjd->bhij", q, k) * (self.head_dim**-0.5)
        if mask is not None:
            sim = sim.masked_fill(~mask[:, None, None, :], -torch.finfo(sim.dtype).max)
        out = torch.einsum("bhij,bhjd->bhid", sim.softmax(dim=-1), v)
        return self.to_out(out.transpose(1, 2).reshape(out.shape[0], out.shape[2], -1))


class PerceiverResampler(nn.Module):
    def __init__(self, dim: int, ctx_dim: int, heads: int, mult: int, latent_count: int, depth: int = 2) -> None:
        super().__init__()
        self.proj_context: nn.Module = nn.Linear(ctx_dim, dim) if ctx_dim != dim else nn.Identity()
        self.latents = nn.Parameter(torch.empty(latent_count, dim))
        nn.init.normal_(self.latents, std=0.02)
        inner = dim * mult * 2 // 3
        self.layers = nn.ModuleList(
            nn.ModuleList(
                [
                    PerceiverAttention(dim, heads),
                    nn.Sequential(nn.Linear(dim, inner * 2), GEGLU(), nn.Linear(inner, dim)),
                ]
            )
            for _ in range(depth)
        )
        self.norm = PerceiverRMSNorm(dim)

    def forward(self, context: Tensor, mask: Tensor | None = None) -> Tensor:
        ctx = self.proj_context(context)
        latents = self.latents.unsqueeze(0).expand(context.shape[0], -1, -1)
        for layer in self.layers:
            if not isinstance(layer, nn.ModuleList):
                raise TypeError("Perceiver has an invalid layer")
            latents = layer[0](latents, ctx, mask) + latents
            latents = layer[1](latents) + latents
        return self.norm(latents)


class LearnedPositionEmbeddings(nn.Module):
    def __init__(self, seq_len: int, dim: int) -> None:
        super().__init__()
        self.emb = nn.Embedding(seq_len, dim)
        self.emb.weight.data.normal_(mean=0.0, std=0.02)

    def forward(self, inputs: Tensor) -> Tensor:
        return self.emb(torch.arange(inputs.shape[1], device=inputs.device))

    def get_fixed_embedding(self, index: int, device: torch.device) -> Tensor:
        return self.emb(torch.tensor([index], device=device)).unsqueeze(0)


class NullPositionEmbeddings(nn.Module):
    zero: Tensor

    def __init__(self, dim: int) -> None:
        super().__init__()
        self.dimension = dim
        self.register_buffer("zero", torch.tensor(0.0), persistent=False)

    def forward(self, position_ids: Tensor) -> Tensor:
        return torch.zeros((*position_ids.shape, self.dimension), device=position_ids.device, dtype=self.zero.dtype)


class GPT2InferenceModel(GPT2PreTrainedModel, GenerationMixin):
    def __init__(
        self, config: GPT2Config, gpt: GPT2Model, pos_emb: LearnedPositionEmbeddings,
        embeddings: nn.Module, norm: nn.Module, linear: nn.Module,
    ) -> None:
        super().__init__(config)
        self.transformer = gpt
        self.text_pos_embedding = pos_emb
        self.embeddings = embeddings
        self.final_norm = norm
        self.lm_head = nn.Sequential(norm, linear)
        self.cached_mel_emb: Tensor | None = None

    def get_output_embeddings(self) -> nn.Module:
        return self.lm_head

    def set_output_embeddings(self, new_embeddings: nn.Module) -> None:
        self.lm_head = new_embeddings

    def store_mel_emb(self, mel_emb: Tensor) -> None:
        self.cached_mel_emb = mel_emb

    def prepare_inputs_for_generation(
        self,
        input_ids: Tensor,
        next_sequence_length: int | None = None,
        past_key_values: Cache | None = None,
        attention_mask: Tensor | None = None,
        inputs_embeds: Tensor | None = None,
        is_first_iteration: bool | None = False,
        **kwargs: GenerationArgument,
    ) -> dict[str, GenerationArgument]:
        del inputs_embeds, is_first_iteration
        tok_types = kwargs.get("token_type_ids")
        tok_types = tok_types if isinstance(tok_types, Tensor) else None
        pos_ids = kwargs.get("position_ids")
        pos_ids = pos_ids if isinstance(pos_ids, Tensor) else None
        use_cache = kwargs.get("use_cache")
        use_cache = use_cache if isinstance(use_cache, bool) else None
        cache_len = past_key_values.get_seq_length() if past_key_values is not None else 0
        if cache_len:
            step = next_sequence_length or 1
            input_ids = input_ids[:, -step:].clone(memory_format=torch.contiguous_format)
            if tok_types is not None:
                tok_types = tok_types[:, -step:].clone(memory_format=torch.contiguous_format)
        if attention_mask is not None and pos_ids is None:
            pos_ids = (attention_mask.long().cumsum(-1) - 1).masked_fill(attention_mask == 0, 0)
        if pos_ids is not None and cache_len:
            pos_ids = pos_ids[:, -input_ids.shape[1] :]
        return {
            "input_ids": input_ids, "past_key_values": past_key_values, "use_cache": use_cache,
            "position_ids": pos_ids, "attention_mask": attention_mask, "token_type_ids": tok_types,
        }

    def forward(
        self,
        input_ids: Tensor | None = None,
        past_key_values: Cache | None = None,
        attention_mask: Tensor | None = None,
        token_type_ids: Tensor | None = None,
        position_ids: Tensor | None = None,
        inputs_embeds: Tensor | None = None,
        encoder_hidden_states: Tensor | None = None,
        encoder_attention_mask: Tensor | None = None,
        use_cache: bool | None = None,
        output_attentions: bool | None = None,
        output_hidden_states: bool | None = None,
        return_dict: bool | None = None,
        **kwargs: GenerationArgument,
    ) -> CausalLMOutputWithCrossAttentions:
        del inputs_embeds, output_attentions, output_hidden_states
        if return_dict is False:
            raise ValueError("IndexTTS 2 generation requires structured model output")
        if self.cached_mel_emb is None:
            raise RuntimeError("The GPT prefix must be stored before generation")
        if input_ids is None:
            raise ValueError("GPT input IDs are required")
        prefix_len = self.cached_mel_emb.shape[1]
        if input_ids.shape[1] != 1:
            audio = self.embeddings(input_ids[:, prefix_len:])
            audio = audio + self.text_pos_embedding(audio)
            prefix = self.cached_mel_emb
            if prefix.shape[0] != audio.shape[0]:
                prefix = prefix.repeat_interleave(audio.shape[0] // prefix.shape[0], dim=0)
            embeddings = torch.cat((prefix, audio), dim=1)
        else:
            if past_key_values is None:
                raise ValueError("Cached GPT generation requires a populated cache")
            audio_pos = past_key_values.get_seq_length() - prefix_len
            if audio_pos < 0:
                raise ValueError("Cached GPT generation is missing its prefix")
            embeddings = self.embeddings(input_ids) + self.text_pos_embedding.get_fixed_embedding(
                audio_pos, input_ids.device
            )
        out = self.transformer(
            inputs_embeds=embeddings, past_key_values=past_key_values, attention_mask=attention_mask,
            token_type_ids=token_type_ids, position_ids=position_ids,
            encoder_hidden_states=encoder_hidden_states, encoder_attention_mask=encoder_attention_mask,
            use_cache=use_cache, **kwargs,
        )
        return CausalLMOutputWithCrossAttentions(
            loss=None, logits=self.lm_head(out.last_hidden_state), past_key_values=out.past_key_values,
            hidden_states=out.hidden_states, attentions=out.attentions, cross_attentions=out.cross_attentions,
        )

    @staticmethod
    def _reorder_cache(past_key_values: Cache, beam_index: torch.LongTensor) -> Cache:
        past_key_values.reorder_cache(beam_index)
        return past_key_values


class UnifiedVoice(nn.Module):
    def __init__(
        self, *, layers: int, model_dim: int, heads: int, max_text_tokens: int, max_mel_tokens: int,
        mel_length_compression: int, number_text_tokens: int, start_text_token: int, stop_text_token: int,
        number_mel_codes: int, start_mel_token: int, stop_mel_token: int,
        emo_condition_module: ConditioningConfig, condition_module: ConditioningConfig | None = None,
        num_languages: int | None = None, cast_emo_input: bool = False, version_label: str = "IndexTTS 2",
    ) -> None:
        super().__init__()
        self.start_text_token, self.stop_text_token = start_text_token, stop_text_token
        self.number_mel_codes, self.start_mel_token, self.stop_mel_token = number_mel_codes, start_mel_token, stop_mel_token
        self.layers, self.heads, self.model_dim = layers, heads, model_dim
        self.max_mel_tokens, self.max_text_tokens = max_mel_tokens, max_text_tokens
        self.cast_emo_input, self.version_label = cast_emo_input, version_label
        self.emo_cond_mask_pad = nn.ConstantPad1d((1, 0), True)
        if condition_module is not None:
            self.cond_mask_pad = nn.ConstantPad1d((32, 0), True)
            self.conditioning_encoder = ConformerEncoder(1_024, condition_module)
            self.perceiver_encoder = PerceiverResampler(
                model_dim, condition_module.output_size, condition_module.attention_heads,
                condition_module.perceiver_multiplier, 32,
            )
            self.speed_emb = nn.Embedding(2, model_dim)
            self.speed_emb.weight.data.zero_()
        else:
            self.spk_emb_proj = nn.Linear(192, model_dim)
        self.emo_conditioning_encoder = ConformerEncoder(1_024, emo_condition_module)
        self.emo_perceiver_encoder = PerceiverResampler(
            1_024, emo_condition_module.output_size, emo_condition_module.attention_heads,
            emo_condition_module.perceiver_multiplier, 1,
        )
        self.text_embedding = nn.Embedding(number_text_tokens + 1, model_dim)
        if num_languages is not None:
            self.lang_embedding = nn.Embedding(num_languages + 1, model_dim)
        self.emo_layer = nn.Linear(model_dim, model_dim)
        self.emovec_layer = nn.Linear(1_024, model_dim)
        self.mel_embedding = nn.Embedding(number_mel_codes, model_dim)
        self.gpt = GPT2Model(
            GPT2Config(
                vocab_size=256, n_positions=max_mel_tokens + max_text_tokens + 5,
                n_embd=model_dim, n_layer=layers, n_head=heads, use_cache=False, bos_token_id=None, eos_token_id=None,
            )
        )
        self.gpt.gradient_checkpointing_enable()
        setattr(self.gpt, "wpe", NullPositionEmbeddings(model_dim))
        del self.gpt.wte
        self.mel_pos_embedding = LearnedPositionEmbeddings(max_mel_tokens + 3, model_dim)
        self.text_pos_embedding = LearnedPositionEmbeddings(max_text_tokens + 2, model_dim)
        self.final_norm = nn.LayerNorm(model_dim)
        self.text_head = nn.Linear(model_dim, number_text_tokens + 1)
        self.mel_head = nn.Linear(model_dim, number_mel_codes)
        self.inference_model: GPT2InferenceModel | None = None

    def prepare_for_inference(self) -> None:
        cfg = GPT2Config(
            vocab_size=self.number_mel_codes, n_positions=self.max_mel_tokens + self.max_text_tokens + 2,
            n_embd=self.model_dim, n_layer=self.layers, n_head=self.heads, use_cache=True,
            bos_token_id=self.start_mel_token, eos_token_id=self.stop_mel_token, pad_token_id=self.stop_mel_token,
        )
        self.inference_model = GPT2InferenceModel(
            cfg, self.gpt, self.mel_pos_embedding, self.mel_embedding, self.final_norm, self.mel_head
        ).eval()
        self.gpt.wte = self.mel_embedding

    def _speed_conditions(self, latent: Tensor, emotion_vector: Tensor, batch: int, device: torch.device) -> Tensor:
        dur = self.speed_emb(torch.zeros(batch, dtype=torch.long, device=device)).unsqueeze(1)
        half = self.speed_emb(torch.ones(batch, dtype=torch.long, device=device)).unsqueeze(1)
        return torch.cat((latent + emotion_vector.unsqueeze(1), half, dur), dim=1)

    def get_conditioning(self, inputs: Tensor, lengths: Tensor) -> Tensor:
        encoded, mask = self.conditioning_encoder(inputs.transpose(1, 2), lengths)
        return self.perceiver_encoder(encoded, self.cond_mask_pad(mask.squeeze(1)))

    def emotion_vector(self, conditioning: Tensor, lengths: Tensor) -> Tensor:
        inp = conditioning.transpose(1, 2)
        if self.cast_emo_input:
            inp = inp.to(self.emovec_layer.weight.dtype)
        encoded, mask = self.emo_conditioning_encoder(inp.transpose(1, 2), lengths)
        pooled = self.emo_perceiver_encoder(encoded, self.emo_cond_mask_pad(mask.squeeze(1))).squeeze(1)
        return self.emo_layer(self.emovec_layer(pooled))

    def merge_emotion_vectors(
        self, spk_cond: Tensor, emo_cond: Tensor, spk_len: Tensor, emo_len: Tensor, strength: float = 1.0
    ) -> Tensor:
        speaker = self.emotion_vector(spk_cond, spk_len)
        return speaker + strength * (self.emotion_vector(emo_cond, emo_len) - speaker)

    def forward(
        self, speech_latent: Tensor, text_inputs: Tensor, text_lengths: Tensor,
        mel_codes: Tensor, mel_code_lengths: Tensor, emo_cond: Tensor, emotion_vector: Tensor | None = None,
    ) -> Tensor:
        if emotion_vector is None:
            emotion_vector = self.emotion_vector(
                emo_cond, torch.full((emo_cond.shape[0],), emo_cond.shape[1], device=emo_cond.device)
            )
        for tokens, lengths, stop in ((text_inputs, text_lengths, self.stop_text_token), (mel_codes, mel_code_lengths, self.stop_mel_token)):
            for b, end in enumerate(lengths.tolist()):
                if end < tokens.shape[-1]:
                    tokens[b, end:] = stop
        text_seq = F.pad(text_inputs, (1, 1), value=self.stop_text_token)
        text_seq[:, 0] = self.start_text_token
        mel_seq = F.pad(mel_codes, (1, 1), value=self.stop_mel_token)
        mel_seq[:, 0] = self.start_mel_token
        conditions = self._speed_conditions(speech_latent, emotion_vector, speech_latent.shape[0], speech_latent.device)
        text_emb = self.text_embedding(text_seq) + self.text_pos_embedding(text_seq)
        mel_emb = self.mel_embedding(mel_seq) + self.mel_pos_embedding(mel_seq)
        hidden = self.final_norm(
            self.gpt(inputs_embeds=torch.cat((conditions, text_emb, mel_emb), dim=1), return_dict=True)
            .last_hidden_state[:, conditions.shape[1] :]
        )
        return hidden[:, -mel_emb.shape[1] :][:, :-2]

    def _generate_codes(
        self, conditions: Tensor, text_inputs: Tensor, options: GenerationOptions, languages: Tensor | None = None
    ) -> Tensor:
        if self.inference_model is None:
            raise RuntimeError(f"{self.version_label} GPT was not prepared for inference")
        batch, padded_len = text_inputs.shape
        target_len = conditions.shape[1] + padded_len + 2
        prefixes, masks = [], []
        for i in range(batch):
            valid = (text_inputs[i] != self.stop_text_token) & (text_inputs[i] != self.start_text_token)
            text = F.pad(text_inputs[i][valid], (1, 1), value=self.start_text_token)
            text[-1] = self.stop_text_token
            text_emb = self.text_embedding(text) + self.text_pos_embedding.emb(torch.arange(text.shape[0], device=text.device))
            if languages is not None:
                text_emb = text_emb + self.lang_embedding(languages[i])
            cond = conditions.squeeze(0) if conditions.shape[0] == 1 else conditions[i]
            pad = padded_len + 2 - text.shape[0]
            parts = ([torch.zeros(pad, conditions.shape[-1], dtype=text_emb.dtype, device=text.device)] if pad else []) + [cond, text_emb]
            mask = torch.ones(target_len + 1, dtype=torch.long, device=text.device)
            if pad:
                mask[:pad] = 0
            prefix = torch.cat(parts)
            if prefix.shape[0] != target_len:
                raise RuntimeError(f"{self.version_label} produced an invalid GPT prefix length")
            prefixes.append(prefix)
            masks.append(mask)
        prefix_batch, attention_mask = torch.stack(prefixes), torch.stack(masks)
        input_ids = torch.ones((batch, prefix_batch.shape[1] + 1), dtype=torch.long, device=text_inputs.device)
        input_ids[:, -1] = self.start_mel_token
        self.inference_model.store_mel_emb(prefix_batch)
        processors = LogitsProcessorList()
        if options.typical_sampling:
            processors.append(TypicalLogitsWarper(mass=options.typical_mass, min_tokens_to_keep=2 if options.num_beams > 1 else 1))
        output = generate_token_ids(
            self.inference_model, input_ids, bos_token_id=self.start_mel_token,
            pad_token_id=self.stop_mel_token, eos_token_id=self.stop_mel_token, attention_mask=attention_mask,
            max_length=input_ids.shape[1] + options.maximum_tokens, logits_processor=processors,
            do_sample=options.do_sample, top_p=options.top_p, top_k=options.top_k, temperature=options.temperature,
            length_penalty=options.length_penalty, num_beams=options.num_beams, repetition_penalty=options.repetition_penalty,
        )
        return output[:, input_ids.shape[1] :]

    def inference_speech(
        self, spk_cond: Tensor, text_inputs: Tensor, emo_cond: Tensor, spk_len: Tensor,
        emo_len: Tensor, emo_vec: Tensor | None, options: GenerationOptions,
    ) -> tuple[Tensor, Tensor]:
        spk_latent = self.get_conditioning(spk_cond.transpose(1, 2), spk_len)
        emo = self.emotion_vector(emo_cond, emo_len) if emo_vec is None else emo_vec
        conditions = self._speed_conditions(spk_latent, emo, text_inputs.shape[0], text_inputs.device)
        return self._generate_codes(conditions, text_inputs, options), spk_latent

    def inference_speech_2_5(
        self, spk_style: Tensor, text_inputs: Tensor, language: Tensor, emo_cond: Tensor,
        emo_len: Tensor, emo_vec: Tensor | None, options: GenerationOptions,
    ) -> Tensor:
        speaker = self.spk_emb_proj(spk_style.to(self.spk_emb_proj.weight.dtype))
        if speaker.ndim == 2:
            speaker = speaker.unsqueeze(1)
        emo = self.emotion_vector(emo_cond, emo_len) if emo_vec is None else emo_vec
        conditions = torch.cat((speaker + emo.unsqueeze(1), speaker.new_zeros((speaker.shape[0], 2, speaker.shape[2]))), dim=1)
        return self._generate_codes(conditions, text_inputs, options, language)
