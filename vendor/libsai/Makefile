CARGO ?= cargo
TARGET := $(abspath ../../target/libsai)

.PHONY: check build clippy fmt fmt-check test
check: fmt-check clippy
	$(CARGO) check --target-dir "$(TARGET)"

build:
	$(CARGO) build --target-dir "$(TARGET)"

clippy:
	$(CARGO) clippy --all-targets --target-dir "$(TARGET)" -- -D warnings

fmt:
	$(CARGO) fmt

fmt-check:
	$(CARGO) fmt --check

test:
	$(CARGO) test --target-dir "$(TARGET)"
