from collections.abc import Callable, Generator
from contextlib import contextmanager
from dataclasses import dataclass
from fractions import Fraction
from functools import lru_cache
import random
from time import perf_counter_ns

import torch
from torch import Tensor
from torch.nn import functional as F
import torchaudio

from api.media import AudioUpload
from api.tts.requests import (
    AudioEmotion,
    DurationTiming,
    FactorEmotion,
    IndexSampling,
    IndexTts2Request,
    SpeakerEmotion,
    SpeedTiming,
    TextEmotion,
)

from .audio_features import decode_audio, mel_spectrogram, speaker_features
from .emotion_text import load_emotion_text_analyzer
from .gpt import GenerationOptions
from .model_loader import IndexModels
from .semantic_codec import EnhancedCodec
from .text import GlossaryTerm, MultilingualTextTokenizer
from .timing import (
    allocate_duration_frames,
    allocate_silence_aware_durations,
    effective_speed_factor,
    frames_for_speed,
    low_energy_token_mask,
    warp_embeddings,
)

type StageTimings = dict[str, int]
_SAMPLE_RATE = 22_050
_HOP_LENGTH = 256
_MAX_ACOUSTIC_SEQUENCE = 8_192
_EMOTION_BIASES = (0.9375, 0.875, 1.0, 1.0, 0.9375, 0.9375, 0.6875, 0.5625)


@contextmanager
def measure_stage(timings: StageTimings | None, name: str, device: torch.device) -> Generator[None]:
    if timings is None:
        yield
        return
    if device.type == "cuda":
        torch.cuda.synchronize(device)
    started = perf_counter_ns()
    yield
    if device.type == "cuda":
        torch.cuda.synchronize(device)
    timings[name] = timings.get(name, 0) + perf_counter_ns() - started


@dataclass(frozen=True, slots=True, eq=False)
class ReferenceFeatures:
    conditioning: Tensor
    prompt_condition: Tensor
    mel: Tensor
    style: Tensor


@dataclass(frozen=True, slots=True)
class SynthesisOutput:
    waveform: Tensor
    sample_rate: int
    speed_factor: Fraction


@dataclass(frozen=True, slots=True)
class EmotionCondition:
    conditioning: Tensor
    vector: Tensor


@torch.inference_mode()
def synthesize(
    models: IndexModels,
    request: IndexTts2Request,
    progress: Callable[[float, str], None] | None = None,
    timings: StageTimings | None = None,
    semantic_tokens: list[list[int]] | None = None,
) -> SynthesisOutput:
    if isinstance(models.tokenizer, MultilingualTextTokenizer) and request.language is None:
        raise ValueError("IndexTTS 2.5 requires a language")
    if progress is not None:
        progress(0.05, "Preparing reference voice")
    with measure_stage(timings, "reference", models.device):
        reference = _reference_features(models, request.voice)
    emotion = _emotion_condition(models, request, reference)
    glossary = [GlossaryTerm(e.term, e.chinese, e.english) for e in request.glossary]
    language: Tensor | None = None
    if isinstance(models.tokenizer, MultilingualTextTokenizer):
        assert request.language is not None
        segments = models.tokenizer.segments(request.text, glossary, request.language, request.max_text_tokens_per_segment)
        language = torch.tensor([models.tokenizer.language_index(request.language)], device=models.device)
    else:
        tokens = models.tokenizer.tokenize(request.text, glossary)
        segments = [
            models.tokenizer.token_ids(seg)
            for seg in models.tokenizer.split_segments(tokens, request.max_text_tokens_per_segment)
        ]
    if not segments:
        raise ValueError("Text produced no IndexTTS tokens")
    duration_frames = (
        allocate_duration_frames(request.timing.seconds, request.intersegment_silence, [len(s) for s in segments])
        if isinstance(request.timing, DurationTiming)
        else None
    )
    max_frames = _MAX_ACOUSTIC_SEQUENCE - reference.prompt_condition.size(1)
    if duration_frames is not None and max(duration_frames) > max_frames:
        raise ValueError("Duration exceeds the acoustic model sequence limit")

    rendered: list[Tensor] = []
    natural_samples = 0
    for idx, segment in enumerate(segments):
        if progress is not None:
            progress(0.15 + 0.75 * idx / len(segments), f"Synthesizing segment {idx + 1} of {len(segments)}")
        embeddings, natural_frames = _semantic_embeddings(
            models, segment, language, reference, emotion, request.sampling, timings, semantic_tokens
        )
        if duration_frames is not None:
            natural_wav = _render(models, embeddings, natural_frames, reference, timings)
            natural_samples += natural_wav.shape[-1]
            target = duration_frames[idx]
            if target == natural_frames:
                wav = natural_wav
            else:
                silence = low_energy_token_mask(natural_wav, token_count=embeddings.size(1))
                durs = allocate_silence_aware_durations(natural_frames, target, silence)
                wav = _render(models, warp_embeddings(embeddings, durs, target), target, reference, timings)
        else:
            if not isinstance(request.timing, SpeedTiming):
                raise RuntimeError("IndexTTS timing mode was not validated")
            target = frames_for_speed(natural_frames, request.timing.factor)
            if target > max_frames:
                raise ValueError("Speed factor exceeds the acoustic model sequence limit")
            wav = _render(models, embeddings, target, reference, timings)
            natural_samples += natural_frames * _HOP_LENGTH
        rendered.append(wav)

    silence_samples = round(request.intersegment_silence * _SAMPLE_RATE)
    parts: list[Tensor] = []
    for idx, wav in enumerate(rendered):
        parts.append(wav)
        if silence_samples and idx < len(rendered) - 1:
            parts.append(torch.zeros(wav.shape[0], silence_samples, dtype=wav.dtype, device=wav.device))
    output = torch.cat(parts, dim=1).clamp(-1, 1)
    speed = effective_speed_factor(natural_samples + silence_samples * (len(rendered) - 1), output.shape[-1])
    if progress is not None:
        progress(0.95, "Finalizing speech")
    return SynthesisOutput(output.cpu(), _SAMPLE_RATE, speed)


@lru_cache(maxsize=4)
def _reference_features(models: IndexModels, audio: AudioUpload) -> ReferenceFeatures:
    wav = decode_audio(audio)
    cond = _semantic_conditioning(models, wav.samples)
    mel = mel_spectrogram(wav, models.device).to(models.dtype)
    target_len = torch.tensor([mel.size(2)], device=models.device)
    prompt_in = cond if isinstance(models.semantic_codec, EnhancedCodec) else models.semantic_codec.quantize(cond)[1]
    prompt = models.acoustic.regulate_length(prompt_in, target_len)
    style = models.speaker_encoder(speaker_features(wav).to(device=models.device, dtype=models.dtype)[None])
    return ReferenceFeatures(cond, prompt, mel, style)


@lru_cache(maxsize=4)
def _emotion_audio_conditioning(models: IndexModels, audio: AudioUpload) -> Tensor:
    return _semantic_conditioning(models, decode_audio(audio).samples)


def _semantic_conditioning(models: IndexModels, audio_24khz: Tensor) -> Tensor:
    audio_16khz = torchaudio.functional.resample(audio_24khz, 24_000, 16_000)
    extracted = models.feature_extractor(audio_16khz.squeeze(0).cpu().numpy(), sampling_rate=16_000, return_tensors="pt")
    feats, mask = extracted["input_features"], extracted["attention_mask"]
    if not isinstance(feats, Tensor) or not isinstance(mask, Tensor):
        raise RuntimeError("Wav2Vec2-BERT feature extraction returned invalid tensors")
    out = models.semantic_model(
        input_features=feats.to(device=models.device, dtype=models.dtype),
        attention_mask=mask.to(models.device),
        output_hidden_states=True,
    )
    if out.hidden_states is None or len(out.hidden_states) <= 17:
        raise RuntimeError("Wav2Vec2-BERT did not return semantic layer 17")
    return (out.hidden_states[17] - models.semantic_mean) / models.semantic_standard_deviation


def _emotion_condition(models: IndexModels, request: IndexTts2Request, reference: ReferenceFeatures) -> EmotionCondition:
    spk_len = torch.tensor([reference.conditioning.shape[1]], device=models.device)
    base = models.gpt.emotion_vector(reference.conditioning, spk_len)
    match request.emotion:
        case SpeakerEmotion():
            return EmotionCondition(reference.conditioning, base)
        case AudioEmotion(audio=audio, strength=strength):
            cond = _emotion_audio_conditioning(models, audio)
            vec = models.gpt.merge_emotion_vectors(
                reference.conditioning, cond, spk_len, torch.tensor([cond.shape[1]], device=models.device), strength
            )
            return EmotionCondition(cond, vec)
        case FactorEmotion(factors=factors, strength=strength, randomize=randomize):
            values = factors.values_in_model_order()
        case TextEmotion(text=text, strength=strength, randomize=randomize):
            values = load_emotion_text_analyzer(models.emotion_text_model, models.device, models.gpt_dtype).analyze(
                text or request.text
            )
    if len(values) != len(_EMOTION_BIASES):
        raise ValueError("IndexTTS requires eight emotion factors")
    adj = [max(0.0, v) * b for v, b in zip(values, _EMOTION_BIASES, strict=True)]
    total = sum(adj)
    factors_scaled = [(v * 0.8 / total if total > 0.8 else v) * strength for v in adj]
    vector = torch.zeros_like(base)
    for factor, emo_group, spk_group in zip(factors_scaled, models.emotion_prototypes, models.speaker_prototypes, strict=True):
        idx = (
            random.randrange(emo_group.shape[0])
            if randomize
            else int(torch.argmax(F.cosine_similarity(reference.style.float(), spk_group.float(), dim=1)))
        )
        vector = vector + factor * emo_group[idx].unsqueeze(0)
    return EmotionCondition(reference.conditioning, vector + (1 - sum(factors_scaled)) * base)


def _semantic_embeddings(
    models: IndexModels, token_ids: list[int], language: Tensor | None, reference: ReferenceFeatures,
    emotion: EmotionCondition, sampling: IndexSampling, timings: StageTimings | None,
    semantic_tokens: list[list[int]] | None,
) -> tuple[Tensor, int]:
    text = torch.tensor(token_ids, dtype=torch.long, device=models.device)[None]
    emo_len = torch.tensor([emotion.conditioning.shape[1]], device=models.device)
    options = GenerationOptions(
        sampling.do_sample, sampling.top_p, sampling.top_k, sampling.temperature, sampling.length_penalty,
        sampling.num_beams, sampling.repetition_penalty, sampling.max_mel_tokens,
        sampling.typical_sampling, sampling.typical_mass,
    )
    if isinstance(models.semantic_codec, EnhancedCodec):
        assert language is not None
        with measure_stage(timings, "gpt_generation", models.device):
            codes = models.gpt.inference_speech_2_5(
                reference.style, text, language, emotion.conditioning, emo_len, emotion.vector, options
            )
        code_len = _trim_code_length(codes, models.gpt.stop_mel_token)
        if semantic_tokens is not None:
            semantic_tokens.append(codes[0, :code_len].tolist())
        with measure_stage(timings, "semantic_codec", models.device):
            embeddings = models.semantic_codec.decode(codes[:, :code_len])
        units = embeddings.size(1)
    else:
        spk_len = torch.tensor([reference.conditioning.shape[1]], device=models.device)
        with measure_stage(timings, "gpt_generation", models.device):
            codes, spk_latent = models.gpt.inference_speech(
                reference.conditioning, text, emotion.conditioning, spk_len, emo_len, emotion.vector, options
            )
        code_len = _trim_code_length(codes, models.gpt.stop_mel_token)
        codes = codes[:, :code_len]
        if semantic_tokens is not None:
            semantic_tokens.append(codes[0].tolist())
        with measure_stage(timings, "gpt_latent", models.device):
            latent = models.acoustic.project_gpt_latent(
                models.gpt(
                    spk_latent, text, torch.tensor([text.shape[-1]], device=models.device),
                    codes, torch.tensor([code_len], device=models.device), emotion.conditioning, emotion.vector,
                )
            )
        with measure_stage(timings, "semantic_codec", models.device):
            embeddings = models.semantic_codec.quantizer.vq2emb(codes.unsqueeze(1)).transpose(1, 2) + latent
        units = code_len
    return embeddings, max(1, units * 43 // 25)


def _trim_code_length(codes: Tensor, stop_token: int) -> int:
    stops = (codes[0] == stop_token).nonzero()
    length = int(stops[0, 0]) if stops.numel() else codes.shape[-1]
    if length < 1:
        raise RuntimeError("IndexTTS generated no semantic audio tokens")
    return length


def _render(
    models: IndexModels, embeddings: Tensor, target_frames: int, reference: ReferenceFeatures, timings: StageTimings | None
) -> Tensor:
    gen_cond = models.acoustic.regulate_length(embeddings, torch.tensor([target_frames], device=models.device))
    condition = torch.cat((reference.prompt_condition, gen_cond), dim=1)
    with measure_stage(timings, "acoustic_flow", models.device):
        mel = models.acoustic.generate_mel(
            condition, torch.tensor([condition.size(1)], device=models.device), reference.mel, reference.style
        )[:, :, reference.mel.size(-1) :]
    with measure_stage(timings, "vocoder", models.device):
        return models.vocoder(mel.to(models.dtype)).squeeze(1)
