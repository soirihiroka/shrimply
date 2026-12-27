# Native inference for the compute server

Python is the default. Set `SHRIMPLY_INFERENCE_BACKEND=native` for the CUDA implementations below. To use Python again, set it to `python` and restart the server. Missing assets or unsupported settings produce a request error. From `compute-server` run

```sh
SHRIMPLY_INFERENCE_BACKEND=native docker compose -f compose.yaml -f compose.dev.yaml up --build -d server
```

## Model coverage

| Model | Rust and CUDA | Python |
| --- | --- | --- |
| IndexTTS 2.0 and 2.5 | Reference encoders, emotion conditioning, generation, acoustic model and vocoder | Audio I/O and the 2.0 SentencePiece frontend |
| Qwen3-TTS 12Hz Base, CustomVoice and VoiceDesign | Speaker encoder, speech codec, talker and code predictor | Tokenization, reference audio decode and mel preparation |
| Whisper small, large-v3-turbo and Distil-Whisper large-v3 | Encoder and greedy decoding with timestamps | Audio features, text decoding and segment formatting |
| Parakeet TDT 0.6B v3 | Encoder and transducer | Processor and transcript formatting |
| Qwen3-ASR 0.6B and Qwen3-ForcedAligner | Recognition and timestamp selection | Processors and segment formatting |
| PP-OCRv6 small | Text detection, crop normalization, padding and batched recognition | Image decoding, boxes, line crops and character mapping |
| MediaPipe Face Landmarker | Full-range detector, 478-point mesh and blendshape network | Batch preparation, pose decomposition and channel mapping |
| SAM2.1 Hiera tiny, small, base-plus and large | Image encoder, prompts, mask decoder and temporal memory | Archive decoding and forward/reverse traversal |
| VGGT-SLAM | VGGT image features, camera, depth and loop-closure match ratios | Checkpoint conversion, SALAD retrieval and the SLAM solver |

Other models keep their existing implementations. Native models share a `shrimply-kernels` directory in the persistent Hugging Face cache. SAM2.1 retains the seed, a bounded history and up to 896 MiB of reusable scratch between frames, then drops request state and scratch buffers. It uses FP32 with SAM2's BF16 memory rounding. MediaPipe Face Landmarker and VGGT use FP32.

## IndexTTS

The first native request prepares missing assets automatically in the persistent Hugging Face volume. Concurrent loaders wait for the same conversion. Later loads reuse the completed files.

The converter reads the original checkpoints and exports a versioned directory of safetensors, tokenizer data, compiled normalization grammars and a Japanese dictionary. It switches the current revision after conversion completes. Keep this directory trusted and writable by the server. It contains the MeCab shared library. For a standalone install, `SHRIMPLY_INDEXTTS25_ASSETS` overrides the 2.5 asset directory. Version 2.0 uses its own `index-tts-2.0` directory.

The Python adapter decodes uploaded audio to 24 kHz mono PCM and encodes the returned waveform as WAV. For 2.5 one call into Rust performs normalization, reference encoding, emotion conditioning, token generation, acoustic synthesis and vocoding. In automatic precision mode, the GPT decoder uses BF16 on supported devices and FP16 otherwise. Its attention and feed-forward projections use packed 16-bit weights and inputs with FP32 accumulation in cuBLAS. Selecting FP32 keeps full precision. The acoustic model and vocoder run in FP32.

Rust memory-maps the reference encoders and text embeddings. It stages encoder weights when a new reference arrives and uploads just the requested embedding rows. The worker caches the last four encoded references. The optional emotion classifier loads on first use.

### IndexTTS memory admission

The scheduler budgets a loaded worker, any text-emotion classifier it has acquired and the workspace for the current request. These are native 2.5 budgets for a short speaker reference and one beam, in MiB.

| Precision | Resident speaker | Extra classifier | Speaker request total | Text emotion request total |
| --- | ---: | ---: | ---: | ---: |
| FP16 or BF16 | 2,560 | 1,536 | 3,584 | 5,120 |
| FP32 | 3,328 | 2,304 | 4,352 | 6,656 |

Speaker, factor and audio conditioning can use the base model. Native text emotion with zero strength skips classification. Once loaded, the classifier stays charged to that worker across subsequent requests until eviction. PyTorch has a separate estimate based on the parameter counts and weight precision of each model component. Its text mode loads the classifier even at zero strength.

The workspace accounts for reference length, segment and mel token limits, beam count, classifier prompt length, target duration and speed. The estimate uses the largest sequential stage and allows for a new speaker on a warm worker. Rust releases scratch between stages and keeps up to 256 MiB after synthesis. Host RAM includes uploaded audio and extra space for first-use conversion when the native assets are missing.

The scheduler checks both total and currently available device memory. These estimates leave room for variation in output length, cache growth and allocator overhead, but cannot guarantee that every request will fit. On an RTX 2060 with a short reference, native FP32 speaker and factor requests fit. Use automatic precision for text emotion on that card.

## Transfers during inference

Slang and cuBLAS share device buffers on the same CUDA stream. The decoding loops run in Rust. IndexTTS keeps the single-beam repetition mask on the GPU and returns one candidate for greedy decoding. Beam search returns at most twice the beam count per beam for deterministic decoding. Sampling with a bounded top-k up to 64 also returns a shortlist. Typical sampling, larger top-k values and unrestricted sampling read the distribution into Rust.

Qwen3-TTS keeps the auxiliary codebooks and codec inputs on the GPU. Rust reads the primary token once per frame to detect the end of speech. Whisper and Qwen3-ASR read the selected token. Parakeet reads its token and duration together. The forced aligner returns only the timestamp decisions.

SAM2 selects masks and updates temporal memory before copying a packed frame result to the host. OCR makes one detection call per image, then Python extracts the line crops and sends all recognition batches in one call. Each batch respects the recognizer's width limit.

## OCR precision and memory estimates

PP-OCRv6 keeps the detector in FP32 to preserve line boundaries. On GPUs with compute capability 7.5 or newer, the recognizer uses packed FP16 dense and pointwise projections with FP32 accumulation. cuBLAS selects Tensor Core kernels where supported. Other GPUs retain FP32 projections. The recognizer uses batched attention on all GPUs.

The scheduler reads the PNG dimensions before admission. The native estimate includes 256 MiB of resident memory, the original RGB upload and workspace proportional to the resized detector area. The PyTorch estimate includes 96 MiB of resident memory and a separate workspace estimate for CPU-resized images. Both allow for recognition batches on small images. Changing image dimensions updates the active reservation while reusing the same model.

Native convolutions process windows in tiles with a 16 MiB target. The OCR worker trims its pool to 128 MiB after detection and after each recognition batch. The estimates are admission budgets. Actual peaks depend on the GPU, driver, allocator and previous requests.

## Runtime and eviction

The server runs inference in a thread pool sized to the available CPU count. Each resident model occupies one thread. When all threads are occupied, the scheduler can evict an idle model to admit another. A worker owns its model until idle expiry, pressure eviction, device change, an unrecoverable error, cancellation or shutdown. `SHRIMPLY_MODEL_IDLE_TTL_SECONDS` defaults to 600. MediaPipe Face Landmarker uses the same idle policy and serializes capture batches. Its native worker retains up to 128 MiB of scratch space between batches. Video generation releases its worker before transferring the output.

The NVIDIA driver can retain CPU metadata for every thread that loads a CUDA module. Each server pool thread can reuse one idle Rust thread. Eviction waits for that thread to drop the model, CUDA module, cuBLAS handle and buffers. The idle thread exits when its caller thread exits.

PyTorch OCR and IndexTTS avoid the safetensors 0.8 PyTorch mmap path, which retains small allocations on each reload. The large speech encoder uses positional reads to avoid a second full checkpoint buffer. PyTorch keeps cuDNN plans per thread. Reusing threads bounds the number of plan caches. Model-specific caches clear before a thread accepts a new worker. On glibc hosts the server also asks the allocator to return free pages after eviction. Python IndexTTS and Open Yukkuri share one UniDic mapping, initialized on first use of Japanese segmentation.

Cancellation wakes blocked queues. A running GPU call can delay cleanup until it returns. The scheduler retains the reservation while the worker exits. CUDA context and library overhead can remain for the server process lifetime. Disk caches survive unloading.

The inference crate runs Slang kernels and cuBLAS on a shared CUDA device context. The shared Slang build crate generates typed Rust parameters and launch metadata from shader reflection. Slang and NVRTC produce PTX during the build. The first load links PTX on the destination GPU and persists a checksummed cubin keyed by compute capability and PTX hash. A different GPU architecture or new kernel code triggers a new link.

## Development

When changing a speech setting, define its limits in `src/api/tts/catalog.py` and parse it in `requests.py`. The HTTP handler creates a `SpeechJob` before admission. Both the memory estimator and the selected worker consume its typed request. Keep backend-specific weight and workspace estimates in `memory.py`. The scheduler uses `ResourceProfile.reservation()` for both capacity checks and accounting.

Both IndexTTS versions live in `src/api/tts/index_tts/`. The package maps public model IDs to checkpoint versions. `model_loader.py` builds PyTorch models for inference and asset export. `prepare_native.py` converts them for `native.py`.

For a complete PyTorch state dictionary, `api.nn.load_checkpoint` constructs a model on the meta device, assigns the checkpoint tensors and then converts them to the requested device and precision. Buffers missing from the state dictionary need real storage before conversion. Keep the model-specific loaders for Transformers and any model that needs custom initialization.

In `native/inference/src`, `module.rs` links PTX and validates the disk cache. `weights.rs` handles safetensor placement and precision conversion. `worker.rs` owns the model thread and preserves CUDA allocation failures for the scheduler's retry logic.

Run these commands from compute-server with the CUDA toolkit, Slang, Rust and OpenFst development files on the paths configured in the Dockerfile. The default CUDA version is 12.6. Use CUDA_VERSION=13.0 with the corresponding toolkit.

```sh
make native
make native-check
make check
uv run --locked python scripts/benchmark_index_tts.py --model 2.5 --runtime compare-native \
    --voice reference.opus --runs 5 --output /tmp/index-comparison
```

By default the benchmark compares PyTorch and native CUDA. To run a single backend use `--runtime stable` for PyTorch or `--runtime native` for Rust. Use `--model 2` for IndexTTS 2.0. The benchmark uses a fresh process for each backend to measure startup. It records warm runs separately. The deterministic comparison uses the same acoustic noise for an untimed waveform check and compares semantic tokens, signal-to-noise ratio, sample rates and lengths. PyTorch allocator statistics exclude native GPU allocations.

## Testing

Pull requests build the native Docker stage for CUDA 12.6 and 13.0. The build compiles the reflected Slang bindings, PTX and CPython extension. `make native-test` checks model ownership and CUDA error handling with no GPU access. `make test` hides CUDA and runs the lightweight Python suite offline. These checks run no model inference.

Run the GPU suite from `compute-server` on a CUDA host with the build environment above. For an already built server image, invoke `/app/.venv/bin/python scripts/test_native_gpu.py` inside the container with the same arguments. The suite requires a visible GPU and uses the native backend. It uses the configured model caches and downloads missing weights on first use.

```sh
make test-gpu
make test-gpu GPU_ARGS="--models ocr"
make test-gpu GPU_ARGS="--models index-memory --voice reference.opus --max-retained-mib 128"
make test-gpu GPU_ARGS="--models ocr sam2 mediapipe qwen-tts index2 index asr --voice reference.opus --face portrait.png --max-retained-mib 128"
```

The default run sends generated PNGs through the in-process HTTP server. It checks rejected uploads, OCR text and geometry, warm reuse across image sizes, and SAM2 masks on both sides of a seed frame. The SAM2 test also injects a native allocation error before and after the first mask, checking that only an untouched stream can be retried. The OCR test links PTX in a temporary kernel cache and verifies that the next worker reuses its CUBIN after idle eviction. It then truncates the test copy and checks that a fresh worker rebuilds it and returns identical OCR results.

For the extended run, supply a clear speech recording and a PNG containing one face. The suite checks MediaPipe Face Landmarker on a face and a blank frame, and validates audio from Qwen3-TTS CustomVoice and IndexTTS 2.0 and 2.5. Selecting `asr` synthesizes English speech with IndexTTS 2.5 and checks the words returned by Whisper Large v3 Turbo, Parakeet TDT and Qwen3-ASR with forced alignment.

The `index-memory` run uses the first five seconds of a voice reference to exercise FP32 and FP16 on a 6 GiB or larger GPU. It checks rejection of invalid sampling settings before admission, classifier admission, warm worker reuse, reservation growth and idle release. Run it with enough free VRAM for the selected card's test cases.

Every model must release its worker and all scheduler reservations after the two-second test idle timeout. Use `--max-retained-mib` on a dedicated GPU to bound the change in free device memory over the run. Other processes on a shared GPU can change this measurement. Request timings include server work and any model preparation. Use the paired benchmark above for speed and waveform comparisons.

### Repeated eviction

Use a dedicated Linux CUDA device with glibc. The eviction test loads a fresh OCR worker each cycle. Supplying a reference also exercises FP16 IndexTTS 2.5 with the text emotion classifier. The test verifies inference results, lets each worker expire and checks resource use in the same server process. The first five cycles of each model warm up runtime caches. The remaining cycles use fixed limits on Python allocation count, glibc heap, resident memory, VRAM, threads and file descriptors. Increase `--cycles` for a longer run. When running outside the image, match the Dockerfile environment before starting Python. The glibc arena limit affects idle resident memory.

```sh
export MALLOC_ARENA_MAX=2 TOKENIZERS_PARALLELISM=false
SHRIMPLY_INFERENCE_BACKEND=python uv run --locked python scripts/test_model_eviction.py --cycles 12 --voice reference.opus
SHRIMPLY_INFERENCE_BACKEND=native uv run --locked python scripts/test_model_eviction.py --cycles 12 --voice reference.opus
```
