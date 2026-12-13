CARGO ?= cargo
TARGET := $(abspath ../../target/libcodec)

.PHONY: all
all:
	+$(CARGO) build --locked --release --manifest-path shrimply-aac/Cargo.toml --target-dir "$(TARGET)"
	+$(CARGO) build --locked --release -p shrimply-audio --target-dir "$(TARGET)"
