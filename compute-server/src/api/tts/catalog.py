from typing import NamedTuple

from api.protocol import AudioInput, TableColumn, TableInput, TextInput, ToggleInput, num, ratio, sel, vis
from api.tts.protocol import InputDefinition, InputGroup, ModelId, ModelInfo
from api.tts.yukkuri.phonetics import VOICE_PRESETS

INDEX_SAMPLE_RATE = 22_050
INDEX_HOP_LENGTH = 256
INDEX_REFERENCE_RATE = 24_000
INDEX_REFERENCE_SECONDS = 15
INDEX_GPT_LAYERS = 24
INDEX_GPT_WIDTH = 1_280
INDEX_MAX_TEXT_TOKENS = 600
INDEX_MAX_MEL_TOKENS = 1_815
INDEX_MAX_ACOUSTIC_SEQUENCE = 8_192

QWEN_TEXT = TextInput(key="text", label="Text", required=True, multiline=True, purpose="text")
LONG_TEXT = TextInput(key="text", label="Text", required=True, multiline=True, max_length=16_384, purpose="text")
PRECISION_INPUT = sel("precision", "Precision", [("auto", "Automatic"), ("bfloat16", "BF16"), ("float16", "FP16"), ("float32", "FP32")], "auto")
QWEN_LANGUAGE = sel(
    "language", "Language",
    [(n, "Auto-detect" if n == "Auto" else n) for n in ("Auto", "Chinese", "English", "Japanese", "Korean", "German", "French", "Russian", "Portuguese", "Spanish", "Italian")],
    "Auto",
)
QWEN_SPEAKER = sel("speaker", "Speaker", [(n, n.replace("_", " ")) for n in ("Vivian", "Serena", "Uncle_Fu", "Dylan", "Eric", "Ryan", "Aiden", "Ono_Anna", "Sohee")], "Vivian")
INDEX_LANGUAGE = sel("language", "Language", [("zh", "Chinese"), ("en", "English"), ("ja", "Japanese"), ("es", "Spanish"), ("ar", "Arabic")], "en")
TIMING_MODE_INPUT = sel("timing_mode", "Timing control", [("speed_factor", "Speed factor", "speed_factor"), ("duration", "Duration", "duration")], "speed_factor")
YUKKURI_LANGUAGE = sel(
    "language", "Language",
    [
        ("auto", "Auto-detect"), ("ja", "Japanese"), ("en", "English"), ("zh", "Chinese"),
        ("es", "Spanish"), ("fr", "French"), ("de", "German"), ("it", "Italian"),
        ("ko", "Korean"), ("ru", "Russian"), ("ipa", "IPA"),
    ],
    "auto",
)
YUKKURI_VOICE = sel("voice", "Voice", [(v.id, v.label) for v in VOICE_PRESETS.values()], "f1")
YUKKURI_CHARACTER = sel("character", "Bandwidth", [("classic", "Standard (16 kHz)"), ("modern", "Wideband (24 kHz)"), ("retro", "Lo-Fi (8 kHz)")], "classic")

QWEN_BASE: list[InputDefinition] = [PRECISION_INPUT, QWEN_TEXT, QWEN_LANGUAGE]
VOICE_CLONE_INPUTS: list[InputDefinition] = [*QWEN_BASE, AudioInput(key="reference_audio", label="Reference audio"), TextInput(key="reference_text", label="Reference transcript", multiline=True)]
VOICE_DESIGN_INPUTS: list[InputDefinition] = [*QWEN_BASE, TextInput(key="instruction", label="Voice description", required=True, multiline=True, max_length=1024)]


class Section(NamedTuple):
    key: str
    label: str
    inputs: list[InputDefinition]
    default_expanded: bool = False


def grouped_model(model_id: ModelId, label: str, items: list[InputDefinition | Section]) -> ModelInfo:
    # Keep the flat input order for synthesis and clients that ignore groups.
    inputs: list[InputDefinition] = []
    groups: list[InputGroup] = []
    for item in items:
        if isinstance(item, Section):
            inputs.extend(item.inputs)
            groups.append(InputGroup(
                key=item.key, label=item.label, inputs=[i.key for i in item.inputs], default_expanded=item.default_expanded,
            ))
        else:
            inputs.append(item)
    return ModelInfo(id=model_id, label=label, inputs=inputs, groups=groups)


GLOSSARY = TableInput(key="glossary", label="Pronunciation glossary", columns=[
    TableColumn(key="term", label="Term", required=True, max_length=256),
    TableColumn(key="chinese", label="Chinese pronunciation"),
    TableColumn(key="english", label="English pronunciation"),
])

INDEX_INPUTS: list[InputDefinition | Section] = [
    LONG_TEXT,
    AudioInput(key="reference_audio", label="Voice reference audio"),
    Section("emotion", "Emotion", [
        sel("emotion_mode", "Emotion source", [("speaker", "Speaker audio"), ("audio", "Emotion audio"), ("factors", "Emotion factors"), ("text", "Emotion text")], "speaker"),
        AudioInput(key="emotion_audio", label="Emotion reference audio", visible_when=vis("emotion_mode", "audio")),
        TextInput(key="emotion_text", label="Emotion description", multiline=True, visible_when=vis("emotion_mode", "text")),
        *(num(f"emotion_{n}", n.capitalize(), 0, 0, ratio(4, 5), ratio(1, 100), visible_when=vis("emotion_mode", "factors")) for n in ("happy", "angry", "sad", "afraid", "disgusted", "melancholic", "surprised", "calm")),
        num("emotion_strength", "Emotion strength", 1, 0, 1, ratio(1, 100), visible_when=vis("emotion_mode", "audio", "factors", "text")),
        ToggleInput(key="randomize_emotion", label="Randomize emotion prototype", visible_when=vis("emotion_mode", "factors", "text")),
    ]),
    Section("timing", "Timing", [
        TIMING_MODE_INPUT,
        num("speed_factor", "Speed factor", 1, ratio(1, INDEX_MAX_ACOUSTIC_SEQUENCE), INDEX_MAX_MEL_TOKENS, ratio(1, 100), purpose="speed_factor", visible_when=vis("timing_mode", "speed_factor")),
        num("duration", "Duration in seconds", 3, ratio(1, 100), 600, ratio(1, 1000), purpose="duration", visible_when=vis("timing_mode", "duration")),
    ]),
    Section("sampling", "Sampling", [
        ToggleInput(key="do_sample", label="Sample semantic tokens", default=True),
        ToggleInput(key="typical_sampling", label="Use typical sampling", visible_when=vis("do_sample", True)),
        num("typical_mass", "Typical probability mass", ratio(9, 10), ratio(1, 100), ratio(99, 100), ratio(1, 100), visible_when=vis("typical_sampling", True)),
        num("top_p", "Top-p", ratio(4, 5), ratio(1, 100), 1, ratio(1, 100)),
        num("top_k", "Top-k", 30, 0, 200),
        num("temperature", "Temperature", ratio(4, 5), ratio(1, 100), 2, ratio(1, 100)),
        num("length_penalty", "Length penalty", 0, -10, 10, ratio(1, 100)),
        num("num_beams", "Beams", 3, 1, 20),
        num("repetition_penalty", "Repetition penalty", 10, ratio(1, 100), 30, ratio(1, 100)),
    ]),
    Section("segments", "Segments", [
        num("max_mel_tokens", "Maximum mel tokens", 1500, 1, INDEX_MAX_MEL_TOKENS),
        num("max_text_tokens_per_segment", "Maximum text tokens per segment", 120, 1, INDEX_MAX_TEXT_TOKENS),
        num("intersegment_silence", "Intersegment silence in seconds", ratio(1, 5), 0, 10, ratio(1, 1000)),
    ]),
    Section(GLOSSARY.key, GLOSSARY.label, [GLOSSARY]),
]

MODELS = [
    ModelInfo(id="Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice", label="Qwen3 TTS 0.6B Custom Voice", inputs=[*QWEN_BASE, QWEN_SPEAKER]),
    ModelInfo(id="Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice", label="Qwen3 TTS 1.7B Custom Voice", inputs=[*QWEN_BASE, QWEN_SPEAKER, TextInput(key="instruction", label="Instruction", multiline=True, max_length=1024)]),
    ModelInfo(id="Qwen/Qwen3-TTS-12Hz-0.6B-Base", label="Qwen3 TTS 0.6B Voice Clone", inputs=VOICE_CLONE_INPUTS),
    ModelInfo(id="Qwen/Qwen3-TTS-12Hz-1.7B-Base", label="Qwen3 TTS 1.7B Voice Clone", inputs=VOICE_CLONE_INPUTS),
    ModelInfo(id="Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign", label="Qwen3 TTS 1.7B Voice Design", inputs=VOICE_DESIGN_INPUTS),
    grouped_model("IndexTeam/IndexTTS-2", "IndexTTS 2", [PRECISION_INPUT, *INDEX_INPUTS]),
    grouped_model("IndexTeam/IndexTTS-2.5", "IndexTTS 2.5", [PRECISION_INPUT, INDEX_LANGUAGE, *INDEX_INPUTS]),
    grouped_model("shrimply/open-yukkuri", "Open Yukkuri", [
        LONG_TEXT,
        YUKKURI_LANGUAGE,
        YUKKURI_VOICE,
        YUKKURI_CHARACTER,
        Section("timing", "Timing", [
            TIMING_MODE_INPUT,
            num("speed_factor", "Speed factor", 1, ratio(1, 4), 5, ratio(1, 20), purpose="speed_factor", visible_when=vis("timing_mode", "speed_factor")),
            num("duration", "Duration in seconds", 3, ratio(1, 10), 600, ratio(1, 100), purpose="duration", visible_when=vis("timing_mode", "duration")),
        ]),
        Section("tone", "Voice tone", [
            num("pitch", "Pitch", 1, ratio(2, 5), ratio(5, 2), ratio(1, 20)),
            num("accent", "Intonation strength", 1, 0, 2, ratio(1, 20)),
            num("timbre", "Vocal tract scale", 1, ratio(7, 10), ratio(7, 5), ratio(1, 20)),
            num("breathiness", "Breathiness", ratio(1, 20), 0, ratio(1, 2), ratio(1, 20)),
        ]),
    ]),
]
