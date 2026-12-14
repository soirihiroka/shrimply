EBI_WEB_DIR := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
# The grammar crates need the same freestanding headers as Tree-sitter.
define wasm_cargo
	@headers=$$($(CARGO) metadata --locked --format-version 1 --filter-platform wasm32-unknown-unknown | bun -e 'import { dirname } from "node:path"; const { packages } = await Bun.stdin.json(); console.log(dirname(packages.find((pkg) => pkg.name === "tree-sitter-language").manifest_path) + "/wasm/include");') && \
	EBI_TREE_SITTER_HEADERS="$$headers" EBI_WEB_CC="$${CC_wasm32_unknown_unknown:-clang}" \
	RUSTFLAGS="$${RUSTFLAGS:+$${RUSTFLAGS} }-C target-feature=+simd128" \
	CC_wasm32_unknown_unknown="$(EBI_WEB_DIR)wasm-cc" $(CARGO) $(1) --target wasm32-unknown-unknown
endef
