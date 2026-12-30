from collections.abc import Mapping, Sequence
from fractions import Fraction
from typing import Any, Literal, Self, TypeVar

import msgspec
from pydantic import BaseModel, ConfigDict, Field, TypeAdapter, model_validator

from api.media import AudioUpload, raw_audio_bytes

type InputPurpose = Literal["text", "duration", "speed_factor"]
type MediaKind = Literal["image", "video", "audio"]
_T = TypeVar("_T")


class ProtocolModel(BaseModel):
    model_config = ConfigDict(extra="forbid", strict=True)


class Rational(ProtocolModel):
    numerator: int
    denominator: int = Field(gt=0)

    def fraction(self) -> Fraction:
        return Fraction(self.numerator, self.denominator)


def ratio(numerator: int, denominator: int = 1) -> Rational:
    return Rational(numerator=numerator, denominator=denominator)


class ErrorEvent(ProtocolModel):
    kind: Literal["error"] = "error"
    code: str
    message: str


class QueuedEvent(ProtocolModel):
    kind: Literal["queued"] = "queued"
    position: int = Field(ge=1)


class FrameProgressEvent(ProtocolModel):
    kind: Literal["progress"] = "progress"
    message: str
    completed_frames: int = Field(ge=0)
    total_frames: int = Field(gt=0)


class ModelProgressEvent[M, S](ProtocolModel):
    kind: Literal["progress"] = "progress"
    message: str
    model: M
    state: S


class ModelResultEvent[R](ProtocolModel):
    kind: Literal["result"] = "result"
    result: R


class ModelsResponse[T](ProtocolModel):
    models: list[T]


def encode_event(event: BaseModel) -> bytes:
    return msgspec.msgpack.encode(event.model_dump(mode="python"))


def decode_event(validator: TypeAdapter[_T], payload: bytes) -> _T:
    return validator.validate_python(msgspec.msgpack.decode(payload))


class VisibleWhen(ProtocolModel):
    input: str = Field(min_length=1)
    values: list[str | bool] = Field(min_length=1)


class SelectOption(ProtocolModel):
    value: str = Field(min_length=1)
    label: str = Field(min_length=1)
    purpose: InputPurpose | None = None


class _InputBase(ProtocolModel):
    key: str = Field(min_length=1)
    label: str = Field(min_length=1)
    visible_when: VisibleWhen | None = None


class TextInput(_InputBase):
    kind: Literal["text"] = "text"
    default: str = ""
    required: bool = False
    multiline: bool = False
    max_length: int = Field(default=4096, gt=0)
    purpose: InputPurpose | None = None


class SelectInput(_InputBase):
    kind: Literal["select"] = "select"
    options: list[SelectOption] = Field(min_length=1)
    default: str = Field(min_length=1)

    @model_validator(mode="after")
    def validate_options(self) -> Self:
        values = [o.value for o in self.options]
        if len(values) != len(set(values)) or self.default not in values:
            raise ValueError(f"Input {self.key} has duplicate options or invalid default")
        return self


class AudioInput(_InputBase):
    kind: Literal["audio"] = "audio"
    required: bool = True


class ToggleInput(_InputBase):
    kind: Literal["toggle"] = "toggle"
    default: bool = False


class NumberInput(_InputBase):
    kind: Literal["number"] = "number"
    default: Rational
    minimum: Rational
    maximum: Rational
    step: Rational
    presentation: Literal["number", "slider"] = "number"
    purpose: InputPurpose | None = None

    @model_validator(mode="after")
    def validate_range(self) -> Self:
        if self.step.numerator <= 0 or not self.minimum.fraction() <= self.default.fraction() <= self.maximum.fraction():
            raise ValueError("Number input step must be positive and default within range")
        return self


class TableColumn(ProtocolModel):
    key: str = Field(min_length=1)
    label: str = Field(min_length=1)
    required: bool = False
    max_length: int = Field(default=1024, gt=0)


class TableInput(_InputBase):
    kind: Literal["table"] = "table"
    columns: list[TableColumn] = Field(min_length=1)

    @model_validator(mode="after")
    def validate_columns(self) -> Self:
        if len({c.key for c in self.columns}) != len(self.columns):
            raise ValueError(f"Input {self.key} has duplicate table columns")
        return self


class MediaInput(_InputBase):
    kind: Literal["media"] = "media"
    accepted: list[MediaKind] = Field(min_length=1)
    minimum_items: int = Field(ge=0)
    maximum_items: int = Field(gt=0, le=12)
    ordered: bool = False

    @model_validator(mode="after")
    def validate_limits(self) -> Self:
        if self.minimum_items > self.maximum_items or len(self.accepted) != len(set(self.accepted)):
            raise ValueError(f"Input {self.key} has invalid media limits or duplicate kinds")
        return self


class TextValue(ProtocolModel):
    kind: Literal["text"]
    value: str


class SelectValue(ProtocolModel):
    kind: Literal["select"]
    value: str


class ToggleValue(ProtocolModel):
    kind: Literal["toggle"]
    value: bool


class NumberValue(ProtocolModel):
    kind: Literal["number"]
    value: Rational


class TableValue(ProtocolModel):
    kind: Literal["table"]
    rows: list[dict[str, str]]


class Media(ProtocolModel):
    kind: MediaKind
    filename: str = Field(min_length=1, max_length=255)
    data: bytes | AudioUpload

    @model_validator(mode="after")
    def validate_data(self) -> Self:
        if not isinstance(self.data, bytes) and self.kind != "audio":
            raise ValueError("Typed audio buffers require audio media kind")
        if not 0 < len(raw_audio_bytes(self.data)) <= 256 * 1024 * 1024:
            raise ValueError("Media must be between 1 byte and 256 MiB")
        return self


class MediaValue(ProtocolModel):
    kind: Literal["media"]
    items: list[Media]


type AnyInputDefinition = TextInput | SelectInput | AudioInput | ToggleInput | NumberInput | TableInput | MediaInput


def validate_model_inputs(
    model_id: str, inputs_list: Sequence[AnyInputDefinition],
    *, allow_toggle_controller: bool = True, check_purposes: bool = False,
) -> None:
    by_key = {item.key: item for item in inputs_list}
    if len(by_key) != len(inputs_list):
        raise ValueError(f"Model {model_id} has duplicate input keys")
    for item in inputs_list:
        if (cond := item.visible_when) is None:
            continue
        ctrl = by_key.get(cond.input)
        if isinstance(ctrl, SelectInput):
            opts = {o.value for o in ctrl.options}
            if any(not isinstance(v, str) or v not in opts for v in cond.values):
                raise ValueError(f"Input {item.key} has an invalid select condition")
        elif allow_toggle_controller and isinstance(ctrl, ToggleInput):
            if any(not isinstance(v, bool) for v in cond.values):
                raise ValueError(f"Input {item.key} has an invalid toggle condition")
        else:
            raise ValueError(f"Input {item.key} has a missing or invalid controller")
    if check_purposes:
        purposes = [i.purpose for i in inputs_list if isinstance(i, (TextInput, NumberInput)) and i.purpose is not None]
        opt_purposes = {o.purpose for i in inputs_list if isinstance(i, SelectInput) for o in i.options if o.purpose is not None}
        if len(purposes) != len(set(purposes)) or not opt_purposes.issubset(purposes):
            raise ValueError(f"Model {model_id} has duplicate or unmatched input purposes")


def validate_request_inputs(
    definitions_list: Sequence[AnyInputDefinition], inputs: Mapping[str, Any],
    *, strip_required_text: bool = False, check_number_step: bool = False,
) -> None:
    defs = {item.key: item for item in definitions_list}
    active = {
        k for k, d in defs.items()
        if (c := d.visible_when) is None or (isinstance(ctrl := inputs.get(c.input), (SelectValue, ToggleValue)) and ctrl.value in c.values)
    }
    unknown, missing = inputs.keys() - active, active - inputs.keys()
    if unknown or missing:
        raise ValueError(f"Unknown/inactive {sorted(unknown)} or missing {sorted(missing)} inputs")
    for k, value in inputs.items():
        match defn := defs[k], value:
            case TextInput(), TextValue():
                if len(value.value) > defn.max_length or (defn.required and not (value.value.strip() if strip_required_text else value.value)):
                    raise ValueError(f"Input {defn.key} is missing or too long")
            case SelectInput(), SelectValue():
                if value.value not in {o.value for o in defn.options}:
                    raise ValueError(f"Input {defn.key} has an invalid selection")
            case AudioInput(), _ if getattr(value, "kind", None) == "audio":
                pass
            case ToggleInput(), ToggleValue():
                pass
            case NumberInput(), NumberValue():
                n, lo, hi = value.value.fraction(), defn.minimum.fraction(), defn.maximum.fraction()
                if not lo <= n <= hi or (check_number_step and (n - lo) % defn.step.fraction()):
                    raise ValueError(f"Input {defn.key} is outside its range or step")
            case TableInput(), TableValue():
                cols = {c.key: c for c in defn.columns}
                for row in value.rows:
                    if row.keys() - cols.keys():
                        raise ValueError(f"Input {defn.key} contains unknown columns")
                    non_empty = _non_empty_row(row)
                    for ck, col in cols.items():
                        cell = row.get(ck, "")
                        if len(cell) > col.max_length or (non_empty and col.required and not cell.strip()):
                            raise ValueError(f"Input {defn.key}.{ck} is missing or too long")
            case MediaInput(), MediaValue():
                if not defn.minimum_items <= len(value.items) <= defn.maximum_items or any(it.kind not in set(defn.accepted) for it in value.items):
                    raise ValueError(f"Input {defn.key} has invalid file count or media kind")
            case _:
                raise ValueError(f"Input {defn.key} has the wrong value type")


def vis(input_key: str, *values: str | bool) -> VisibleWhen:
    return VisibleWhen(input=input_key, values=list(values))


def sel(
    key: str, label: str, options: Sequence[tuple[str, str] | tuple[str, str, InputPurpose] | SelectOption],
    default: str, *, visible_when: VisibleWhen | None = None,
) -> SelectInput:
    built = [o if isinstance(o, SelectOption) else SelectOption(value=o[0], label=o[1], purpose=o[2] if len(o) == 3 else None) for o in options]
    return SelectInput(key=key, label=label, options=built, default=default, visible_when=visible_when)


def num(
    key: str, label: str, default: Rational | int, minimum: Rational | int, maximum: Rational | int,
    step: Rational | int = 1, *, presentation: Literal["number", "slider"] = "number",
    purpose: InputPurpose | None = None, visible_when: VisibleWhen | None = None,
) -> NumberInput:
    def r(v: Rational | int) -> Rational: return v if isinstance(v, Rational) else ratio(v)
    return NumberInput(key=key, label=label, default=r(default), minimum=r(minimum), maximum=r(maximum), step=r(step), presentation=presentation, purpose=purpose, visible_when=visible_when)


def get_input(inputs: Mapping[str, Any], key: str, expected: type[_T]) -> _T:
    if not isinstance(val := inputs[key], expected):
        raise ValueError(f"Input {key} has the wrong value type")
    return val


def get_text(inputs: Mapping[str, Any], key: str) -> str: return get_input(inputs, key, TextValue).value
def get_select(inputs: Mapping[str, Any], key: str) -> str: return get_input(inputs, key, SelectValue).value
def get_toggle(inputs: Mapping[str, Any], key: str) -> bool: return get_input(inputs, key, ToggleValue).value
def get_number(inputs: Mapping[str, Any], key: str) -> Fraction: return get_input(inputs, key, NumberValue).value.fraction()


def _non_empty_row(row: Mapping[str, str]) -> bool:
    return any(cell.strip() for cell in row.values())


def get_table(inputs: Mapping[str, Any], key: str) -> list[dict[str, str]]:
    return [row for row in get_input(inputs, key, TableValue).rows if _non_empty_row(row)]


def get_int(inputs: Mapping[str, Any], key: str) -> int:
    if (val := get_number(inputs, key)).denominator != 1:
        raise ValueError(f"Input {key} must be an integer")
    return val.numerator
