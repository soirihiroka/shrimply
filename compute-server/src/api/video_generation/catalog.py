from api.protocol import MediaInput, SelectInput, TextInput, num, ratio, sel, vis
from api.video_generation.protocol import InputDefinition, ModelInfo, ModelOutput

WORKFLOW = sel(
    "workflow", "Workflow",
    [("t2va", "Text to audio-video"), ("fl2va", "First/last frame to audio-video"), ("ref2va", "References to audio-video")],
    "t2va",
)
PROMPT = TextInput(key="prompt", label="Prompt", required=True, multiline=True, max_length=16_384)
RESOLUTION = sel(
    "resolution", "Resolution",
    [("768x768", "Square · 768×768"), ("960x544", "Landscape · 960×544"), ("576x768", "Portrait · 576×768"), ("custom", "Custom")],
    "768x768",
)
H3_COMMON: list[InputDefinition] = [
    PROMPT, RESOLUTION,
    num("width", "Width", 768, 32, 2048, 32, visible_when=vis("resolution", "custom")),
    num("height", "Height", 768, 32, 2048, 32, visible_when=vis("resolution", "custom")),
    num("duration", "Requested duration in seconds", 5, 5, 15),
    num("steps", "Scheduler steps", 30, 2, 100),
    num("seed", "Seed", 42, 0, 4_294_967_295),
    sel("attention", "Attention", [("auto", "Automatic"), ("default", "Default"), ("flash3", "Flash Attention 3")], "auto"),
    sel("quantization", "Quantization", [("bf16", "None (BF16)"), ("int8", "INT8 weight-only")], "bf16"),
    sel("memory", "Memory mode", [("normal", "Normal"), ("low_vram", "Low VRAM")], "normal", visible_when=vis("quantization", "bf16")),
    MediaInput(key="first_frame", label="First frame", accepted=["image"], minimum_items=0, maximum_items=1, visible_when=vis("workflow", "fl2va")),
    MediaInput(key="last_frame", label="Last frame", accepted=["image"], minimum_items=0, maximum_items=1, visible_when=vis("workflow", "fl2va")),
]
REFERENCES = MediaInput(
    key="references", label="Ordered references", accepted=["image", "video", "audio"],
    minimum_items=1, maximum_items=12, ordered=True, visible_when=vis("workflow", "ref2va"),
)
LORA_SCALE = num("lora_scale", "Sketch LoRA strength", 1, 0, 4, ratio(1, 100), presentation="slider")
WAN_NEGATIVE_PROMPT = TextInput(
    key="negative_prompt", label="Negative prompt", multiline=True, max_length=16_384,
    default=(
        "Bright tones, overexposed, static, blurred details, subtitles, style, "
        "works, paintings, images, overall gray, worst quality, low quality, "
        "JPEG compression residue, ugly, incomplete, extra fingers, poorly drawn "
        "hands, poorly drawn faces, deformed, disfigured, misshapen limbs, fused "
        "fingers, still picture, messy background, three legs, many people in the "
        "background, walking backwards"
    ),
)
WAN_TAIL: list[InputDefinition] = [
    num("steps", "Scheduler steps", 50, 2, 100),
    num("guidance_scale", "Guidance scale", 5, 1, 10, ratio(1, 10), presentation="slider"),
    num("seed", "Seed", 42, 0, 4_294_967_295),
]
SKETCH_WORKFLOW = SelectInput(key="workflow", label="Workflow", options=WORKFLOW.options[:2], default="t2va")

MODELS = [
    ModelInfo(id="MiniMaxAI/MiniMax-H3", label="MiniMax H3 Base", inputs=[WORKFLOW, *H3_COMMON, REFERENCES], output=ModelOutput(video=True, audio=True)),
    ModelInfo(id="Inner-Reflections/MiniMax-H3-Looping-Sketch-Anime", label="MiniMax H3 Looping Sketch Anime", inputs=[SKETCH_WORKFLOW, *H3_COMMON, LORA_SCALE], output=ModelOutput(video=True, audio=True)),
    ModelInfo(
        id="Wan-AI/Wan2.1-T2V-1.3B-Diffusers", label="Wan 2.1 T2V 1.3B",
        inputs=[PROMPT, WAN_NEGATIVE_PROMPT, sel("resolution", "Resolution", [("832x480", "Landscape · 832×480"), ("480x832", "Portrait · 480×832")], "832x480"), *WAN_TAIL],
        output=ModelOutput(video=True, audio=False),
    ),
    ModelInfo(
        id="Wan-AI/Wan2.2-TI2V-5B-Diffusers", label="Wan 2.2 TI2V 5B",
        inputs=[
            sel("workflow", "Workflow", [("t2v", "Text to video"), ("i2v", "Image to video")], "t2v"),
            PROMPT, WAN_NEGATIVE_PROMPT,
            sel("resolution", "Resolution", [("1280x704", "Landscape · 1280×704"), ("704x1280", "Portrait · 704×1280")], "1280x704"),
            *WAN_TAIL,
            MediaInput(key="first_frame", label="First frame", accepted=["image"], minimum_items=1, maximum_items=1, visible_when=vis("workflow", "i2v")),
        ],
        output=ModelOutput(video=True, audio=False),
    ),
]
