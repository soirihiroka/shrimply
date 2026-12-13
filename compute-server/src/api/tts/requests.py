from fractions import Fraction
from typing import Annotated, Literal, Self

from pydantic import Field, TypeAdapter, model_validator

from api.protocol import get_input, get_int, get_number, validate_request_inputs
from api.tts.catalog import MODELS
from api.tts.protocol import (
    Audio, AudioValue, ModelInfo, NumberValue, Precision, ProtocolModel,
    SelectValue, SynthesisRequest, TableValue, TextValue, ToggleValue,
)

type QwenLanguage = Literal[
    "Auto", "Chinese", "English", "Japanese", "Korean", "German",
    "French", "Russian", "Portuguese", "Spanish", "Italian",
]
type QwenSpeaker = Literal["Vivian", "Serena", "Uncle_Fu", "Dylan", "Eric", "Ryan", "Aiden", "Ono_Anna", "Sohee"]
type IndexLanguage = Literal["zh", "en", "ja", "es", "ar"]
type IndexModelId = Literal["IndexTeam/IndexTTS-2", "IndexTeam/IndexTTS-2.5"]
type CustomVoiceModelId = Literal["Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice", "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice"]
type VoiceCloneModelId = Literal["Qwen/Qwen3-TTS-12Hz-0.6B-Base", "Qwen/Qwen3-TTS-12Hz-1.7B-Base"]

QWEN_LANGUAGE_VALIDATOR = TypeAdapter(QwenLanguage)
QWEN_SPEAKER_VALIDATOR = TypeAdapter(QwenSpeaker)
INDEX_LANGUAGE_VALIDATOR = TypeAdapter(IndexLanguage)
INDEX_MODEL_VALIDATOR = TypeAdapter(IndexModelId)
PRECISION_VALIDATOR = TypeAdapter(Precision)
_EMOTION_NAMES = ("happy", "angry", "sad", "afraid", "disgusted", "melancholic", "surprised", "calm")


class QwenCustomVoiceRequest(ProtocolModel):
    mode: Literal["qwen_custom_voice"] = "qwen_custom_voice"
    model: CustomVoiceModelId
    text: str = Field(min_length=1, max_length=4096)
    language: QwenLanguage
    speaker: QwenSpeaker
    instruction: str | None = Field(default=None, max_length=1024)

    @model_validator(mode="after")
    def validate_instruction_support(self) -> Self:
        if self.model.endswith("0.6B-CustomVoice") and self.instruction:
            raise ValueError("The 0.6B Custom Voice model has no instruction input")
        return self


class QwenVoiceCloneRequest(ProtocolModel):
    mode: Literal["qwen_voice_clone"] = "qwen_voice_clone"
    model: VoiceCloneModelId
    text: str = Field(min_length=1, max_length=4096)
    language: QwenLanguage
    reference_audio: Audio
    reference_text: str | None = Field(default=None, max_length=4096)
    audio_only: bool

    @model_validator(mode="after")
    def validate_reference_text(self) -> Self:
        if not self.audio_only and not self.reference_text:
            raise ValueError("A reference transcript is required outside audio-only mode")
        return self


class QwenVoiceDesignRequest(ProtocolModel):
    mode: Literal["qwen_voice_design"] = "qwen_voice_design"
    model: Literal["Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign"]
    text: str = Field(min_length=1, max_length=4096)
    language: QwenLanguage
    instruction: str = Field(min_length=1, max_length=1024)


class SpeakerEmotion(ProtocolModel):
    mode: Literal["speaker"] = "speaker"


class AudioEmotion(ProtocolModel):
    mode: Literal["audio"] = "audio"
    audio: Audio
    strength: float = Field(ge=0.0, le=1.0, allow_inf_nan=False)


class EmotionFactors(ProtocolModel):
    happy: float = Field(ge=0.0, le=0.8, allow_inf_nan=False)
    angry: float = Field(ge=0.0, le=0.8, allow_inf_nan=False)
    sad: float = Field(ge=0.0, le=0.8, allow_inf_nan=False)
    afraid: float = Field(ge=0.0, le=0.8, allow_inf_nan=False)
    disgusted: float = Field(ge=0.0, le=0.8, allow_inf_nan=False)
    melancholic: float = Field(ge=0.0, le=0.8, allow_inf_nan=False)
    surprised: float = Field(ge=0.0, le=0.8, allow_inf_nan=False)
    calm: float = Field(ge=0.0, le=0.8, allow_inf_nan=False)

    def values_in_model_order(self) -> list[float]:
        return list(self.model_dump().values())


class FactorEmotion(ProtocolModel):
    mode: Literal["factors"] = "factors"
    factors: EmotionFactors
    strength: float = Field(ge=0.0, le=1.0, allow_inf_nan=False)
    randomize: bool


class TextEmotion(ProtocolModel):
    mode: Literal["text"] = "text"
    text: str | None = Field(default=None, max_length=4096)
    strength: float = Field(ge=0.0, le=1.0, allow_inf_nan=False)
    randomize: bool


type IndexEmotion = Annotated[SpeakerEmotion | AudioEmotion | FactorEmotion | TextEmotion, Field(discriminator="mode")]


class SpeedTiming(ProtocolModel):
    mode: Literal["speed_factor"] = "speed_factor"
    factor: Fraction

    @model_validator(mode="after")
    def validate_factor(self) -> Self:
        if self.factor <= 0:
            raise ValueError("Speed factor must be positive")
        return self


class DurationTiming(ProtocolModel):
    mode: Literal["duration"] = "duration"
    seconds: Fraction

    @model_validator(mode="after")
    def validate_seconds(self) -> Self:
        if self.seconds <= 0:
            raise ValueError("Duration must be positive")
        return self


type IndexTiming = Annotated[SpeedTiming | DurationTiming, Field(discriminator="mode")]


class IndexSampling(ProtocolModel):
    do_sample: bool
    typical_sampling: bool
    typical_mass: float = Field(gt=0.0, lt=1.0, allow_inf_nan=False)
    top_p: float = Field(gt=0.0, le=1.0, allow_inf_nan=False)
    top_k: int = Field(ge=0)
    temperature: float = Field(gt=0.0, allow_inf_nan=False)
    length_penalty: float = Field(allow_inf_nan=False)
    num_beams: int = Field(ge=1)
    repetition_penalty: float = Field(gt=0.0, allow_inf_nan=False)
    max_mel_tokens: int = Field(ge=1, le=1815)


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
    max_text_tokens_per_segment: int = Field(ge=1, le=600)
    intersegment_silence: Fraction
    glossary: list[GlossaryEntry]

    @model_validator(mode="after")
    def validate_silence_precision(self) -> Self:
        if self.model == "IndexTeam/IndexTTS-2.5" and self.language is None:
            raise ValueError("IndexTTS 2.5 requires a language")
        if self.model == "IndexTeam/IndexTTS-2" and self.language is not None:
            raise ValueError("IndexTTS 2 does not accept a language")
        if not 0 <= self.intersegment_silence <= 10:
            raise ValueError("Intersegment silence must be between 0 and 10 seconds")
        if self.intersegment_silence * 1000 % 1:
            raise ValueError("Intersegment silence must resolve to a whole millisecond")
        return self


type ModelRequest = Annotated[
    QwenCustomVoiceRequest | QwenVoiceCloneRequest | QwenVoiceDesignRequest | IndexTts2Request,
    Field(discriminator="mode"),
]


def model_info(request: SynthesisRequest) -> ModelInfo:
    for model in MODELS:
        if model.id == request.model:
            return model
    raise ValueError(f"Unknown text-to-speech model {request.model}")


def request_precision(request: SynthesisRequest) -> Precision:
    return PRECISION_VALIDATOR.validate_python(get_input(request.inputs, "precision", SelectValue).value)


def request_text(request: SynthesisRequest) -> str:
    val = request.inputs.get("text")
    return val.value if isinstance(val, TextValue) else ""


def _parse_index_emotion(request: SynthesisRequest) -> IndexEmotion:
    inp = request.inputs
    mode = get_input(inp, "emotion_mode", SelectValue).value
    if mode == "speaker":
        return SpeakerEmotion()
    strength = float(get_number(inp, "emotion_strength"))
    if mode == "audio":
        return AudioEmotion(audio=get_input(inp, "emotion_audio", AudioValue).value, strength=strength)
    randomize = get_input(inp, "randomize_emotion", ToggleValue).value
    if mode == "text":
        return TextEmotion(text=get_input(inp, "emotion_text", TextValue).value or None, strength=strength, randomize=randomize)
    if mode != "factors":
        raise ValueError(f"Unknown IndexTTS 2 emotion mode {mode}")
    return FactorEmotion(
        factors=EmotionFactors(**{n: float(get_number(inp, f"emotion_{n}")) for n in _EMOTION_NAMES}),
        strength=strength, randomize=randomize,
    )


def parse_request(request: SynthesisRequest) -> ModelRequest:
    inp = request.inputs
    validate_request_inputs(model_info(request).inputs, inp, require_all_visible=True)
    if request.model in ("IndexTeam/IndexTTS-2", "IndexTeam/IndexTTS-2.5"):
        model = INDEX_MODEL_VALIDATOR.validate_python(request.model)
        tmode = get_input(inp, "timing_mode", SelectValue).value
        if tmode == "speed_factor":
            timing: IndexTiming = SpeedTiming(factor=get_number(inp, "speed_factor"))
        elif tmode == "duration":
            timing = DurationTiming(seconds=get_number(inp, "duration"))
        else:
            raise ValueError(f"Unknown IndexTTS 2 timing mode {tmode}")
        do_sample = get_input(inp, "do_sample", ToggleValue).value
        typical = get_input(inp, "typical_sampling", ToggleValue).value if do_sample else False
        return IndexTts2Request(
            model=model, text=get_input(inp, "text", TextValue).value,
            language=INDEX_LANGUAGE_VALIDATOR.validate_python(get_input(inp, "language", SelectValue).value) if model == "IndexTeam/IndexTTS-2.5" else None,
            voice=get_input(inp, "reference_audio", AudioValue).value,
            emotion=_parse_index_emotion(request), timing=timing,
            sampling=IndexSampling(
                do_sample=do_sample, typical_sampling=typical,
                typical_mass=float(get_number(inp, "typical_mass")) if typical else 0.9,
                top_p=float(get_number(inp, "top_p")), top_k=get_int(inp, "top_k"),
                temperature=float(get_number(inp, "temperature")), length_penalty=float(get_number(inp, "length_penalty")),
                num_beams=get_int(inp, "num_beams"), repetition_penalty=float(get_number(inp, "repetition_penalty")),
                max_mel_tokens=get_int(inp, "max_mel_tokens"),
            ),
            max_text_tokens_per_segment=get_int(inp, "max_text_tokens_per_segment"),
            intersegment_silence=get_number(inp, "intersegment_silence"),
            glossary=[
                GlossaryEntry(term=r["term"], chinese=r.get("chinese") or None, english=r.get("english") or None)
                for r in get_input(inp, "glossary", TableValue).rows
            ],
        )
    language = QWEN_LANGUAGE_VALIDATOR.validate_python(get_input(inp, "language", SelectValue).value)
    text_val = get_input(inp, "text", TextValue).value
    match request.model:
        case "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice" | "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice":
            inst = get_input(inp, "instruction", TextValue).value if "instruction" in inp else None
            return QwenCustomVoiceRequest(
                model=request.model, text=text_val, language=language,
                speaker=QWEN_SPEAKER_VALIDATOR.validate_python(get_input(inp, "speaker", SelectValue).value),
                instruction=inst or None,
            )
        case "Qwen/Qwen3-TTS-12Hz-0.6B-Base" | "Qwen/Qwen3-TTS-12Hz-1.7B-Base":
            ref = get_input(inp, "reference_text", TextValue).value.strip() or None
            return QwenVoiceCloneRequest(
                model=request.model, text=text_val, language=language,
                reference_audio=get_input(inp, "reference_audio", AudioValue).value, reference_text=ref, audio_only=ref is None,
            )
        case "Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign":
            return QwenVoiceDesignRequest(
                model=request.model, text=text_val, language=language, instruction=get_input(inp, "instruction", TextValue).value
            )
        case _:
            raise ValueError(f"Model {request.model} is not a Qwen model")
