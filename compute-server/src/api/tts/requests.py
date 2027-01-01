from fractions import Fraction
from typing import Annotated, Literal, Self

from pydantic import Field, TypeAdapter, ValidateAs, model_validator

from api.protocol import (
    ProtocolModel, get_input, get_int, get_number, get_select, get_table, get_text, get_toggle,
    validate_request_inputs,
)
from api.tts.catalog import INDEX_MAX_MEL_TOKENS, INDEX_MAX_TEXT_TOKENS, MODELS
from api.tts.index_tts import MODEL_VERSIONS
from api.tts.protocol import Audio, AudioValue, ModelId, ModelInfo, Precision, SynthesisRequest
from api.tts.yukkuri import LanguageId as YukkuriLanguage, SoundCharacter as YukkuriCharacter, VoiceId as YukkuriVoice

type QwenLanguage = Literal["Auto", "Chinese", "English", "Japanese", "Korean", "German", "French", "Russian", "Portuguese", "Spanish", "Italian"]
type QwenSpeaker = Literal["Vivian", "Serena", "Uncle_Fu", "Dylan", "Eric", "Ryan", "Aiden", "Ono_Anna", "Sohee"]
type IndexLanguage = Literal["zh", "en", "ja", "es", "ar"]
type IndexModelId = Literal["IndexTeam/IndexTTS-2", "IndexTeam/IndexTTS-2.5"]
type CustomVoiceModelId = Literal["Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice", "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice"]
type VoiceCloneModelId = Literal["Qwen/Qwen3-TTS-12Hz-0.6B-Base", "Qwen/Qwen3-TTS-12Hz-1.7B-Base"]
type UnitFloat = Annotated[float, Field(ge=0.0, le=1.0, allow_inf_nan=False)]
type EmotionFloat = Annotated[float, Field(ge=0.0, le=0.8, allow_inf_nan=False)]
type PosFloat = Annotated[float, Field(gt=0.0, allow_inf_nan=False)]
type PosFraction = Annotated[Fraction, Field(gt=0)]

QWEN_LANGUAGE_VALIDATOR = TypeAdapter(QwenLanguage)
QWEN_SPEAKER_VALIDATOR = TypeAdapter(QwenSpeaker)
INDEX_LANGUAGE_VALIDATOR = TypeAdapter(IndexLanguage)
INDEX_MODEL_VALIDATOR = TypeAdapter(IndexModelId)
YUKKURI_LANGUAGE_VALIDATOR = TypeAdapter(YukkuriLanguage)
YUKKURI_VOICE_VALIDATOR = TypeAdapter(YukkuriVoice)
YUKKURI_CHARACTER_VALIDATOR = TypeAdapter(YukkuriCharacter)
_EMOTION_NAMES = ("happy", "angry", "sad", "afraid", "disgusted", "melancholic", "surprised", "calm")
_MODELS_BY_ID: dict[str, ModelInfo] = {m.id: m for m in MODELS}


class _QwenRequest(ProtocolModel):
    text: str = Field(min_length=1, max_length=4096)
    language: QwenLanguage


class QwenCustomVoiceRequest(_QwenRequest):
    mode: Literal["qwen_custom_voice"] = "qwen_custom_voice"
    model: CustomVoiceModelId
    speaker: QwenSpeaker
    instruction: str | None = Field(default=None, max_length=1024)

    @model_validator(mode="after")
    def validate_instruction_support(self) -> Self:
        if self.model.endswith("0.6B-CustomVoice") and self.instruction:
            raise ValueError("The 0.6B Custom Voice model has no instruction input")
        return self


class QwenVoiceCloneRequest(_QwenRequest):
    mode: Literal["qwen_voice_clone"] = "qwen_voice_clone"
    model: VoiceCloneModelId
    reference_audio: Audio
    reference_text: str | None = Field(default=None, max_length=4096)
    audio_only: bool

    @model_validator(mode="after")
    def validate_reference_text(self) -> Self:
        if not self.audio_only and not self.reference_text:
            raise ValueError("A reference transcript is required outside audio-only mode")
        return self


class QwenVoiceDesignRequest(_QwenRequest):
    mode: Literal["qwen_voice_design"] = "qwen_voice_design"
    model: Literal["Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign"]
    instruction: str = Field(min_length=1, max_length=1024)


class SpeakerEmotion(ProtocolModel):
    mode: Literal["speaker"] = "speaker"


class AudioEmotion(ProtocolModel):
    mode: Literal["audio"] = "audio"
    audio: Audio
    strength: UnitFloat


class EmotionFactors(ProtocolModel):
    happy: EmotionFloat
    angry: EmotionFloat
    sad: EmotionFloat
    afraid: EmotionFloat
    disgusted: EmotionFloat
    melancholic: EmotionFloat
    surprised: EmotionFloat
    calm: EmotionFloat

    def values_in_model_order(self) -> list[float]:
        return list(self.model_dump().values())


class FactorEmotion(ProtocolModel):
    mode: Literal["factors"] = "factors"
    factors: EmotionFactors
    strength: UnitFloat
    randomize: bool


class TextEmotion(ProtocolModel):
    mode: Literal["text"] = "text"
    text: str | None = Field(default=None, max_length=4096)
    strength: UnitFloat
    randomize: bool


type IndexEmotion = Annotated[SpeakerEmotion | AudioEmotion | FactorEmotion | TextEmotion, Field(discriminator="mode")]


class SpeedTiming(ProtocolModel):
    mode: Literal["speed_factor"] = "speed_factor"
    factor: PosFraction


class DurationTiming(ProtocolModel):
    mode: Literal["duration"] = "duration"
    seconds: PosFraction


type IndexTiming = Annotated[SpeedTiming | DurationTiming, Field(discriminator="mode")]


class IndexSampling(ProtocolModel):
    do_sample: bool
    typical_sampling: bool
    typical_mass: float = Field(gt=0.0, lt=1.0, allow_inf_nan=False)
    top_p: float = Field(gt=0.0, le=1.0, allow_inf_nan=False)
    top_k: int = Field(ge=0)
    temperature: PosFloat
    length_penalty: float = Field(allow_inf_nan=False)
    num_beams: int = Field(ge=1)
    repetition_penalty: PosFloat
    max_mel_tokens: int = Field(ge=1, le=INDEX_MAX_MEL_TOKENS)


class GlossaryEntry(ProtocolModel):
    term: str = Field(min_length=1, max_length=256)
    chinese: str | None = Field(default=None, min_length=1, max_length=1024)
    english: str | None = Field(default=None, min_length=1, max_length=1024)

    @model_validator(mode="after")
    def validate_pronunciation(self) -> Self:
        if self.chinese is None and self.english is None:
            raise ValueError("A glossary term needs a Chinese or English pronunciation")
        return self


class IndexTts2Request(ProtocolModel):
    mode: Literal["index_tts_2"] = "index_tts_2"
    model: IndexModelId
    text: str = Field(min_length=1, max_length=16_384)
    language: IndexLanguage | None = None
    voice: Audio
    emotion: IndexEmotion
    timing: IndexTiming
    sampling: IndexSampling
    max_text_tokens_per_segment: int = Field(ge=1, le=INDEX_MAX_TEXT_TOKENS)
    intersegment_silence: Fraction
    glossary: list[GlossaryEntry]

    @model_validator(mode="after")
    def validate_silence_precision(self) -> Self:
        if (self.model == "IndexTeam/IndexTTS-2.5") != (self.language is not None):
            raise ValueError("Language is required for IndexTTS 2.5 and forbidden for IndexTTS 2")
        if not 0 <= self.intersegment_silence <= 10 or self.intersegment_silence * 1000 % 1:
            raise ValueError("Intersegment silence must be between 0 and 10 seconds in whole milliseconds")
        return self


class OpenYukkuriRequest(ProtocolModel):
    mode: Literal["open_yukkuri"] = "open_yukkuri"
    model: Literal["shrimply/open-yukkuri"] = "shrimply/open-yukkuri"
    text: str = Field(min_length=1, max_length=16_384)
    language: YukkuriLanguage
    voice: YukkuriVoice
    character: YukkuriCharacter
    timing: IndexTiming
    pitch: Annotated[float, Field(ge=0.4, le=2.5, allow_inf_nan=False)]
    accent: Annotated[float, Field(ge=0.0, le=2.0, allow_inf_nan=False)]
    timbre: Annotated[float, Field(ge=0.7, le=1.4, allow_inf_nan=False)]
    breathiness: Annotated[float, Field(ge=0.0, le=0.5, allow_inf_nan=False)]

    @model_validator(mode="after")
    def _validate_text(self) -> Self:
        if not self.text.strip():
            raise ValueError("Text must not be empty or whitespace")
        return self


type ModelRequest = Annotated[
    QwenCustomVoiceRequest | QwenVoiceCloneRequest | QwenVoiceDesignRequest | IndexTts2Request | OpenYukkuriRequest,
    Field(discriminator="mode"),
]


class SpeechJob(ProtocolModel):
    request: ModelRequest
    precision: Precision

    def for_worker(self, model: ModelId, precision: Precision) -> ModelRequest:
        if self.request.model != model or self.precision != precision:
            raise ValueError(f"Speech request does not match worker {model} ({precision})")
        return self.request


def _parse_index_emotion(inp) -> IndexEmotion:
    mode = get_select(inp, "emotion_mode")
    if mode == "speaker":
        return SpeakerEmotion()
    strength = float(get_number(inp, "emotion_strength"))
    if mode == "audio":
        return AudioEmotion(audio=get_input(inp, "emotion_audio", AudioValue).value, strength=strength)
    randomize = get_toggle(inp, "randomize_emotion")
    if mode == "text":
        return TextEmotion(text=get_text(inp, "emotion_text") or None, strength=strength, randomize=randomize)
    if mode != "factors":
        raise ValueError(f"Unknown IndexTTS 2 emotion mode {mode}")
    return FactorEmotion(factors=EmotionFactors(**{n: float(get_number(inp, f"emotion_{n}")) for n in _EMOTION_NAMES}), strength=strength, randomize=randomize)


def parse_request(request: SynthesisRequest) -> ModelRequest:
    inp = request.inputs
    if (model := _MODELS_BY_ID.get(request.model)) is None:
        raise ValueError(f"Unknown text-to-speech model {request.model}")
    validate_request_inputs(model.inputs, inp)
    def parse_timing() -> IndexTiming:
        tmode = get_select(inp, "timing_mode")
        if tmode == "speed_factor":
            return SpeedTiming(factor=get_number(inp, "speed_factor"))
        if tmode == "duration":
            return DurationTiming(seconds=get_number(inp, "duration"))
        raise ValueError(f"Unknown timing mode {tmode}")

    if request.model == "shrimply/open-yukkuri":
        return OpenYukkuriRequest(
            text=get_text(inp, "text"),
            language=YUKKURI_LANGUAGE_VALIDATOR.validate_python(get_select(inp, "language")),
            voice=YUKKURI_VOICE_VALIDATOR.validate_python(get_select(inp, "voice")),
            character=YUKKURI_CHARACTER_VALIDATOR.validate_python(get_select(inp, "character")),
            timing=parse_timing(),
            pitch=float(get_number(inp, "pitch")),
            accent=float(get_number(inp, "accent")),
            timbre=float(get_number(inp, "timbre")),
            breathiness=float(get_number(inp, "breathiness")),
        )
    if request.model in MODEL_VERSIONS:
        mid, timing = INDEX_MODEL_VALIDATOR.validate_python(request.model), parse_timing()
        do_sample = get_toggle(inp, "do_sample")
        typical = get_toggle(inp, "typical_sampling") if do_sample else False
        def f(k: str) -> float: return float(get_number(inp, k))
        return IndexTts2Request(
            model=mid, text=get_text(inp, "text"),
            language=INDEX_LANGUAGE_VALIDATOR.validate_python(get_select(inp, "language")) if mid == "IndexTeam/IndexTTS-2.5" else None,
            voice=get_input(inp, "reference_audio", AudioValue).value, emotion=_parse_index_emotion(inp), timing=timing,
            sampling=IndexSampling(
                do_sample=do_sample, typical_sampling=typical, typical_mass=f("typical_mass") if typical else 0.9,
                top_p=f("top_p"), top_k=get_int(inp, "top_k"), temperature=f("temperature"), length_penalty=f("length_penalty"),
                num_beams=get_int(inp, "num_beams"), repetition_penalty=f("repetition_penalty"), max_mel_tokens=get_int(inp, "max_mel_tokens"),
            ),
            max_text_tokens_per_segment=get_int(inp, "max_text_tokens_per_segment"),
            intersegment_silence=get_number(inp, "intersegment_silence"),
            glossary=[
                GlossaryEntry(
                    term=r["term"].strip(),
                    chinese=r.get("chinese", "").strip() or None,
                    english=r.get("english", "").strip() or None,
                )
                for r in get_table(inp, "glossary")
            ],
        )
    language, text_val = QWEN_LANGUAGE_VALIDATOR.validate_python(get_select(inp, "language")), get_text(inp, "text")
    match request.model:
        case "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice" | "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice":
            return QwenCustomVoiceRequest(
                model=request.model, text=text_val, language=language,
                speaker=QWEN_SPEAKER_VALIDATOR.validate_python(get_select(inp, "speaker")),
                instruction=(get_text(inp, "instruction") if "instruction" in inp else None) or None,
            )
        case "Qwen/Qwen3-TTS-12Hz-0.6B-Base" | "Qwen/Qwen3-TTS-12Hz-1.7B-Base":
            ref = get_text(inp, "reference_text").strip() or None
            return QwenVoiceCloneRequest(model=request.model, text=text_val, language=language, reference_audio=get_input(inp, "reference_audio", AudioValue).value, reference_text=ref, audio_only=ref is None)
        case "Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign":
            return QwenVoiceDesignRequest(model=request.model, text=text_val, language=language, instruction=get_text(inp, "instruction"))
        case _:
            raise ValueError(f"Model {request.model} is not a Qwen model")


def _speech_job(wire: SynthesisRequest) -> SpeechJob:
    request = parse_request(wire)
    precision = get_select(wire.inputs, "precision") if "precision" in wire.inputs else "auto"
    return SpeechJob.model_validate({"request": request, "precision": precision})


# Validate the wire format once, before scheduling or starting a worker.
SPEECH_JOB_VALIDATOR = TypeAdapter(Annotated[SpeechJob, ValidateAs(SynthesisRequest, _speech_job)])
