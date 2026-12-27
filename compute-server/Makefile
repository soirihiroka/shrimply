.PHONY: check
check:
	uv run --locked ruff check
	uv run --locked pyrefly check

CUDA_VERSION ?= 12.6
NATIVE_FLAGS = --locked --manifest-path native/Cargo.toml --features shrimply-inference/cuda$(firstword $(subst ., ,$(CUDA_VERSION)))
.PHONY: native native-check native-fmt
native:
	PYO3_BUILD_EXTENSION_MODULE=1 cargo build --workspace $(NATIVE_FLAGS) --release
	cp native/target/release/lib_shrimply_inference.so native/target/extension.so
	mv native/target/extension.so src/_shrimply_inference.so
native-check:
	cargo clippy --workspace $(NATIVE_FLAGS) -- -D warnings
native-fmt:
	cargo fmt --manifest-path native/Cargo.toml --all

.PHONY: native-test test test-gpu
native-test:
	cargo test $(NATIVE_FLAGS) --release --lib -p shrimply-inference

test:
	CUDA_VISIBLE_DEVICES="" HF_HUB_OFFLINE=1 PYTHONPATH=src uv run --locked python -m unittest discover -s tests

test-gpu: native
	uv run --locked python scripts/test_native_gpu.py $(GPU_ARGS)
