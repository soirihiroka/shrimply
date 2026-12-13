from typing import Annotated, Literal, Self, get_args

from pydantic import BeforeValidator, Field, TypeAdapter, model_validator

from api.gpu import Precision
from api.media import AudioUpload
from api.protocol import (
    AudioInput,
    ErrorEvent,
    InputPurpose,
    NumberInput,
    NumberValue,
    ProtocolModel,
    QueuedEvent,
    Rational,
    SelectInput,
    SelectOption,
    SelectValue,
    TableColumn,
    TableInput,
    TableValue,
    TextInput,
    TextValue,
    ToggleInput,
    ToggleValue,
    VisibleWhen,
    ratio,
    validate_model_inputs,
)

type ModelId = Literal[
    "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice",
    "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice",
    "Qwen/Qwen3-TTS-12Hz-0.6B-Base",
    "Qwen/Qwen3-TTS-12Hz-1.7B-Base",
    "Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign",
    "IndexTeam/IndexTTS-2",
    "IndexTeam/IndexTTS-2.5",
]
type WorkerState = Literal["stopped", "loading", "generating", "ready"]
MODEL_IDS: tuple[ModelId, ...] = get_args(ModelId.__value__)


def validate_reference_audio(value):
    if isinstance(value, dict):
        if set(value) == {"wav"}:
            wav = value["wav"]
            if (
                not isinstance(wav, bytes)
                or len(wav) < 44
                or wav[:4] != b"RIFF"
                or wav[8:12] != b"WAVE"
            ):
                raise ValueError("Audio must contain WAV data")
            value = {"kind": "encoded", "data": wav}
        data = value.get("data")
    else:
        data = getattr(value, "data", None)
    if isinstance(data, bytes) and len(data) > 64 * 1024 * 1024:
        raise ValueError("Reference audio exceeds the 64 MiB limit")
    return value


type Audio = Annotated[AudioUpload, BeforeValidator(validate_reference_audio)]


class AudioValue(ProtocolModel):
    kind: Literal["audio"]
    value: Audio


type InputDefinition = Annotated[
    TextInput | SelectInput | AudioInput | ToggleInput | NumberInput | TableInput,
    Field(discriminator="kind"),
]
type InputValue = Annotated[
    TextValue | SelectValue | AudioValue | ToggleValue | NumberValue | TableValue,
    Field(discriminator="kind"),
]


class ModelInfo(ProtocolModel):
    id: ModelId
    label: str = Field(min_length=1)
    inputs: list[InputDefinition]

    @model_validator(mode="after")
    def validate_input_keys(self) -> Self:
        validate_model_inputs(self.id, self.inputs, check_purposes=True)
        return self


class ModelsResponse(ProtocolModel):
    models: list[ModelInfo]


class SynthesisRequest(ProtocolModel):
    model: ModelId
    inputs: dict[str, InputValue]


class Speech(ProtocolModel):
    wav: bytes = Field(min_length=44)
    speed_factor: Rational = ratio(1)

    @model_validator(mode="after")
    def validate_result(self) -> Self:
        if self.wav[:4] != b"RIFF" or self.wav[8:12] != b"WAVE":
            raise ValueError("Speech must contain WAV audio")
        if self.speed_factor.numerator <= 0:
            raise ValueError("Speech speed factor must be positive")
        return self


class ProgressEvent(ProtocolModel):
    kind: Literal["progress"] = "progress"
    message: str
    model: ModelId
    state: WorkerState


class ResultEvent(ProtocolModel):
    kind: Literal["result"] = "result"
    result: Speech


type WorkerEvent = Annotated[
    ProgressEvent | ResultEvent | ErrorEvent, Field(discriminator="kind")
]
type StreamEvent = Annotated[
    QueuedEvent | ProgressEvent | ResultEvent | ErrorEvent,
    Field(discriminator="kind"),
]
SYNTHESIS_REQUEST_VALIDATOR = TypeAdapter(SynthesisRequest)
WORKER_EVENT_VALIDATOR = TypeAdapter(WorkerEvent)

__all__ = [
    "Audio",
    "AudioInput",
    "AudioValue",
    "ErrorEvent",
    "InputDefinition",
    "InputPurpose",
    "InputValue",
    "MODEL_IDS",
    "ModelId",
    "ModelInfo",
    "ModelsResponse",
    "NumberInput",
    "NumberValue",
    "Precision",
    "ProgressEvent",
    "ProtocolModel",
    "QueuedEvent",
    "Rational",
    "ResultEvent",
    "SYNTHESIS_REQUEST_VALIDATOR",
    "SelectInput",
    "SelectOption",
    "SelectValue",
    "Speech",
    "StreamEvent",
    "SynthesisRequest",
    "TableColumn",
    "TableInput",
    "TableValue",
    "TextInput",
    "TextValue",
    "ToggleInput",
    "ToggleValue",
    "VisibleWhen",
    "WORKER_EVENT_VALIDATOR",
    "WorkerEvent",
    "WorkerState",
    "ratio",
]
