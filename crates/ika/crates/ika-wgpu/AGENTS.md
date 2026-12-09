# Shaders

- Author built-in Ika shaders in Slang (`shaders/*.slang`) and register their entry points in `build.rs`.
- Use `shrimply-slang-build` to generate WGSL for WebGPU. Load the generated shader from `OUT_DIR` and use reflected bindings where applicable.
