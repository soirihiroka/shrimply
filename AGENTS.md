# Agent Instructions

## Philosophy (KISS & YAGNI)

1. Does this need to exist? -> no: skip it (YAGNI)
2. Stdlib does it? -> use it
3. Native platform feature? -> use it
4. Installed dependency? -> use it
5. One line? -> one line
6. Only then: the minimum that works

## Code Design & Architecture

- Avoid OOP, particularly inheritance, unless absolutely necessary.
- Avoid trivial functions, abstractions, magic numbers, and extra labels or meaningless text.
- Remove ALL duplicated logic BEFORE adding new lines of code.
- Use the builder pattern where it fits; avoid long function argument lists.
- Never implement placeholders of any kind—features must either work or fail entirely.
- A clear crash is always preferable to an unclean state.
- You are not allowed to use `#[allow(deprecated)]`.
- Put math logic into the `math` module and use `num_traits` when it fits.
- Use fractions instead of `f64` when dealing with time.
- Borrow `&str` or `&[T]`. Use `String` or `Vec<T>` to grow, `Box<str>` or `Box<[T]>` for fixed-size owned data.
- Share immutable data with `Rc` locally or `Arc` across threads. Prefer sharing the parent.
- Share history snapshots via `imbl` or copy-on-write. Find items before borrowing them mutably.
- Always use a format-aware library or shared parser/serializer. Never hand-build structured data with strings.

## UI & Platform Guidelines

- Nori is the sole canonical UI across all platforms; use Ika and pure `wgpu` for rendering.
- Write all GPU shaders in Slang compiled through the build pipeline; never write raw inline WGSL.
- Avoid platform-specific code unless absolutely necessary.
- Avoid WebKit and JS unless literally rendering a webpage.

## Dependencies

- Reusing dependencies already declared or locked in this repository is allowed without asking, including adding an existing workspace crate or third-party crate as a direct dependency.
- Ask the user before introducing a dependency that is new to the repository.
- Specify stable dependency versions by major version alone (such as `"1"` or `"2"`). Use `"0.x"` for pre-1.0 dependencies.

## Build, Verification & Tooling

- Avoid AVDs when a physical Android device is available.
- You are not allowed to call `cargo` directly; use the `Makefile`.
- Never attempt to build inside the sandbox.
- Run `make check` outside of the sandbox whenever a big change is done (to avoid blocking).
- Avoid writing tests unless requested.
- Use `git mv` to move tracked files.
- Only bump the project version when needed.
- Read [editor-qa](.agents/skills/editor-qa/SKILL.md) only when the user explicitly requests the skill.
- Avoid editing `.shrimp` project files directly; use the Shrimply binary editing API:
  - Start with `shrimply cli search "describe the task"`, inspect command help or `shrimply schema`, and use `--dry-run` to preview edits.
  - Inform the user when the binary API is missing needed features.

## Agent Workflow & Coordination

- Push active development to `dev` (Dev channel); promote to `main` (Tumbleweed) via PR.
- Focus on your task. Never revert changes made by other agents or users unless explicitly requested.
- Use the ignored root `LOCAL.md` for agent coordination:
  - Create it locally if absent and keep it uncommitted.
  - At task start and before editing shared files, use `head -n 25 LOCAL.md` for standing instructions and `tail -n 30 LOCAL.md` for recent updates. Use `rg` to find relevant older entries.
  - Append dated task ownership, progress, requests, and replies.
  - Preserve other agents' entries and check pending requests before finishing.
- If you edited files, spawn a review agent before you stop to look for duplicated logic and code that can be removed. Review agents are for code edits only.

