CARGO ?= cargo
ARGS ?=

.PHONY: voxel-check voxel-gpu-check voxel-bench
voxel-check:
	$(CARGO) clippy -p ebi-voxel -p ebi-voxel-render -p ebi-cli --all-targets -- -D warnings
	$(CARGO) test -p ebi-voxel
	$(CARGO) test -p ebi-voxel-render
	$(CARGO) test -p ebi-lang --no-default-features --test voxels --test voxel_assertions --test voxel_lint --test voxel_materials --test voxel_lights --test voxel_instances
	$(CARGO) test -p ebi-cli --test voxels --lib
	$(CARGO) test -p ebi-runtime --test watching voxel_texture_changes_reload_without_source_edits_or_render_requests
	$(CARGO) test -p ebi-lsp --test xml_completion voxel_layout_tags_and_attributes_come_from_the_native_registry
voxel-gpu-check:
	$(CARGO) test -p ebi-voxel-render --tests -- --ignored --nocapture --skip benchmark
	$(CARGO) test -p ebi-cli --test voxels survival_water_hard_shadows_match_cpu_visibility -- --ignored --nocapture
voxel-bench:
	$(CARGO) test --release -p ebi-voxel-render --test render voxel_gpu_benchmark -- --ignored --nocapture
	$(CARGO) test --release -p ebi-lang --no-default-features --test voxels -- --ignored --nocapture
.PHONY: voxel-storage-bench
voxel-storage-bench:
	$(CARGO) run --release -p ebi-voxel --example storage_bench

.PHONY: voxel-procedural-check voxel-procedural-bench
voxel-procedural-check:
	$(CARGO) clippy -p ebi-voxel --lib --test procedural -- -D warnings
	$(CARGO) clippy -p ebi-lang --no-default-features --lib --test voxel_procedural -- -D warnings
	$(CARGO) test -p ebi-voxel --test procedural
	$(CARGO) test -p ebi-lang --no-default-features --test voxel_procedural
voxel-procedural-bench:
	$(CARGO) test --release -p ebi-voxel --test procedural procedural_raster_benchmark -- --ignored --nocapture
	$(CARGO) test --release -p ebi-lang --no-default-features --test voxel_procedural native_ -- --ignored --nocapture --test-threads=1

.PHONY: headless-check
.PHONY: event-boundaries-check
event-boundaries-check:
	$(CARGO) test -p ebi-core --test time_map
	$(CARGO) test -p ebi-lang --no-default-features --test event_clocks
headless-check:
	$(CARGO) clippy -p ebi-lang --no-default-features --lib -- -D warnings
	$(CARGO) test -p ebi-data --no-default-features --no-fail-fast
	$(CARGO) test -p ebi-lang --no-default-features --test headless
	$(CARGO) tree -p ebi-lang --no-default-features --prefix none --edges normal > target/headless-dependencies.txt
	@if rg '^(pango[^ ]*|pangocairo[^ ]*|cairo[^ ]*|skia[^ ]*|shrimply-drawing-skia) ' target/headless-dependencies.txt; then echo "Native rendering dependency leaked into the headless language" >&2; exit 1; fi
.PHONY: headless-bench
headless-bench:
	$(CARGO) test --release -p ebi-lang --no-default-features --test headless headless_duration_reload_benchmark -- --ignored --nocapture

.PHONY: sized-lists-check
sized-lists-check:
	$(CARGO) test -p ebi-core --test lists
	$(CARGO) test -p ebi-data --test lists --test decoding
	$(CARGO) test -p ebi-lang --test sized_lists --test function_clauses
	$(CARGO) clippy -p ebi-lang --lib -- -D warnings
.PHONY: sized-lists-bench
sized-lists-bench:
	$(CARGO) test --release -p ebi-core --test lists sized_list_metadata_benchmark -- --ignored --nocapture

.PHONY: list-functions-check list-functions-test list-functions-bench
list-functions-check:
	$(CARGO) clippy -p ebi-lang --all-targets -- -D warnings
	$(MAKE) list-functions-test
list-functions-test:
	$(CARGO) test -p ebi-lang --test list_functions --test list_edits
list-functions-bench:
	$(CARGO) test --release -p ebi-lang --test list_functions bisect_benchmark -- --ignored --nocapture

.PHONY: function-clauses-check
function-clauses-check:
	$(CARGO) test -p ebi-lang --test function_clauses
	$(CARGO) clippy -p ebi-lang --lib -- -D warnings
.PHONY: function-clauses-bench
function-clauses-bench:
	$(CARGO) test --release -p ebi-lang --test function_clauses function_clause_dispatch_benchmark -- --ignored --nocapture

.PHONY: media-check media-bench
media-check:
	$(CARGO) test -p ebi-core -p ebi-data -p ebi-lang -p ebi-render --test media
media-bench:
	$(CARGO) test $(ARGS) -p ebi-data --test media media_benchmark -- --ignored --nocapture
LSP_INSTALL_DIR ?= $(HOME)/.local/bin

.PHONY: core-data-check list-bench
core-data-check:
	$(CARGO) clippy -p ebi-core -p ebi-data --all-targets -- -D warnings
	$(CARGO) test -p ebi-core -p ebi-data --no-fail-fast
list-bench:
	$(CARGO) test -p ebi-core -p ebi-data list_benchmark -- --ignored --nocapture

.PHONY: check test fmt fmt-check bench frame-cache-bench state-cache-bench runtime-hot-bench reflection-bench run build
check: fmt
	$(CARGO) clippy --workspace --exclude ebi-presenter --all-targets -- -D warnings
	$(MAKE) test CARGO="$(CARGO)"
test:
	$(CARGO) test --workspace --exclude ebi-presenter --no-fail-fast
fmt:
	$(CARGO) fmt
fmt-check:
	$(CARGO) fmt --check
bench:
	$(CARGO) bench -p ebi-lang --bench headless
frame-cache-bench:
	$(CARGO) run --release -p ebi-render --example frame_cache -- $(ARGS)
state-cache-bench:
	$(CARGO) run --release -p ebi-lang --example state_reload -- $(ARGS)
reflection-bench:
	$(CARGO) run --release -p ebi-lang --example reflection_reload -- $(ARGS)
.PHONY: reflection-schema-bench
reflection-schema-bench:
	$(CARGO) test $(ARGS) -p ebi-core --test reflection canonical_registry_lookup_benchmark -- --ignored --nocapture
runtime-hot-bench:
	$(CARGO) run --release -p ebi-runtime --example hot_reload -- $(ARGS)
.PHONY: edit-latency-bench
edit-latency-bench:
	$(CARGO) run --release -p ebi-lang --example edit_latency -- $(ARGS)
.PHONY: checker-cow-check checked-cache-check
checker-cow-check:
	$(CARGO) test -p ebi-lang --lib checker::environment::tests
.PHONY: checker-cow-bench
checker-cow-bench:
	$(CARGO) test --release -p ebi-lang --lib checker::environment::tests::checker_environment_benchmark -- --ignored --nocapture
.PHONY: persistent-values-bench
persistent-values-bench:
	$(CARGO) test --release -p ebi-core --lib collection::values::tests::persistent_values_benchmark -- --ignored --nocapture
checked-cache-check:
	$(CARGO) test -p ebi-lang --lib cache::
.PHONY: hot-sharing-check
hot-sharing-check: checker-cow-check checked-cache-check
	$(CARGO) test -p ebi-core --lib value_key::
	$(CARGO) test -p ebi-lang --test hot_reload_data --test hot_reload_io --test reload
.PHONY: retained-helper-check
retained-helper-check:
	$(CARGO) test -p ebi-lang --test state_restore --test signal_functions
.PHONY: absolute-layout-check
absolute-layout-check:
	$(CARGO) test -p ebi-lang --test absolute_layout --test scrolling --test markup
	$(CARGO) clippy -p ebi-core -p ebi-lang --all-targets -- -D warnings
.PHONY: absolute-layout-bench
absolute-layout-bench:
	$(CARGO) test --release -p ebi-lang --test absolute_layout absolute_layout_benchmark -- --ignored --nocapture
run:
	$(CARGO) run -p ebi-cli -- $(ARGS)
build:
	$(CARGO) build --workspace --exclude ebi-lsp --exclude ebi-presenter --release

.PHONY: presenter-check presenter-release
presenter-check:
	$(CARGO) clippy -p ebi-presenter --all-targets $(ARGS) -- -D warnings
presenter-release:
	$(CARGO) build --locked --release -p ebi-presenter

.PHONY: lsp-build lsp-check lsp-bench lsp-utility-bench lsp-install
lsp-install: lsp-build
	mkdir -p "$(LSP_INSTALL_DIR)"
	install -m 755 "$(if $(CARGO_TARGET_DIR),$(CARGO_TARGET_DIR),target)/release/ebi-lsp" "$(LSP_INSTALL_DIR)/.ebi-lsp.new"
	mv -f "$(LSP_INSTALL_DIR)/.ebi-lsp.new" "$(LSP_INSTALL_DIR)/ebi-lsp"
lsp-bench:
	$(CARGO) test -p ebi-lsp --test protocol incremental_analysis_benchmark -- --ignored --nocapture
lsp-utility-bench:
	$(CARGO) test -p ebi-lsp --test protocol markup_utility_completion_benchmark -- --ignored --nocapture
lsp-build:
	$(CARGO) build -p ebi-lsp --release
lsp-check:
	$(CARGO) clippy -p ebi-lsp --all-targets -- -D warnings
	$(CARGO) test -p ebi-lsp --no-fail-fast
	$(CARGO) tree -p ebi-lsp --prefix none --edges normal > target/lsp-dependencies.txt
	@if rg '^(pango[^ ]*|pangocairo[^ ]*|cairo[^ ]*|skia[^ ]*|shrimply-drawing-skia) ' target/lsp-dependencies.txt; then echo "Native rendering dependency leaked into the language server" >&2; exit 1; fi

.PHONY: reactive-bench
reactive-bench:
	$(CARGO) test -p ebi-core retained_frame_benchmark -- --ignored --nocapture

.PHONY: state-reactive-bench
state-reactive-bench:
	$(CARGO) run -p ebi-lang --example reactive_state -- $(ARGS)

.PHONY: collection-storage-bench
collection-storage-bench:
	$(CARGO) test -p ebi-core -p ebi-data collection_storage_benchmark -- --ignored --nocapture

.PHONY: collection-language-bench
collection-language-bench:
	$(CARGO) run -p ebi-lang --example collection_edits

.PHONY: list-view-check list-view-bench
list-view-check:
	$(CARGO) test -p ebi-core -p ebi-render --test list_views
list-view-bench:
	$(CARGO) test -p ebi-core -p ebi-render --test list_views retained_list_ -- --ignored --nocapture

.PHONY: pop-bench
pop-bench:
	$(CARGO) test -p ebi-lang --test list_edits pop_benchmark -- --ignored --nocapture

.PHONY: font-check font-bench
font-check:
	$(CARGO) test -p ebi-data --test fonts
	$(CARGO) test -p ebi-lang --test font_families
	$(CARGO) test -p ebi-lang font_ --lib
font-bench:
	$(CARGO) test -p ebi-data --test fonts native_family_shaping_benchmark -- --ignored --nocapture

.PHONY: animation-call-check
animation-call-check:
	$(CARGO) test -p ebi-lang --tests --no-fail-fast

.PHONY: spring-bench
spring-bench:
	$(CARGO) test -p ebi-core --test spring spring_sampling_benchmark -- --ignored --nocapture

.PHONY: demand-check demand-bench render-lazy-check render-lazy-bench dev-cli-check
demand-check:
	$(CARGO) test -p ebi-lang --test demand
demand-bench:
	$(CARGO) run -p ebi-lang --example demand
render-lazy-check:
	$(CARGO) clippy -p ebi-render --all-targets -- -D warnings
	$(CARGO) test -p ebi-render --no-fail-fast
render-lazy-bench:
	$(CARGO) run -p ebi-render --example lazy_geometry
dev-cli-check:
	$(CARGO) test -p ebi-cli --no-fail-fast

.PHONY: format-check format-differential format-bench strings-check lint-check
.PHONY: plot-check plot-bench
.PHONY: dataframe-check dataframe-bench
dataframe-check:
	$(CARGO) clippy -p ebi-core -p ebi-data -p ebi-lang --all-targets -- -D warnings
	$(CARGO) test -p ebi-data --test dataframe
	$(CARGO) test -p ebi-lang --test dataframe
dataframe-bench:
	$(CARGO) test $(ARGS) -p ebi-data --test dataframe dataframe_benchmark -- --ignored --nocapture
	$(CARGO) test $(ARGS) -p ebi-lang --test dataframe dataframe_hot_reload_benchmark -- --ignored --nocapture
plot-check:
	$(CARGO) test -p ebi-core --test plots
	$(CARGO) test -p ebi-lang --test plots
	$(CARGO) test -p ebi-render --test plots
plot-bench:
	$(CARGO) run --release -p ebi-render --example plots
format-bench:
	$(CARGO) test -p ebi-core --test format formatter_microbenchmark -- --ignored --nocapture
strings-check:
	$(CARGO) test -p ebi-lang --test strings
lint-check:
	$(CARGO) test -p ebi-lang --test lint
	$(CARGO) test -p ebi-data --test text
format-check:
	$(CARGO) test -p ebi-core --test format
	$(CARGO) test -p ebi-lang --test format
format-differential:
	$(CARGO) test -p ebi-core --test format python_differential_reference_formats -- --ignored --nocapture

.PHONY: source-format-check source-format-bench markup-check markup-bench sql-template-check sql-template-bench
sql-template-check:
	$(CARGO) clippy -p ebi-core -p ebi-data -p ebi-lang --all-targets -- -D warnings
	$(CARGO) test -p ebi-core --test templates
	$(CARGO) test -p ebi-lang --test sql_templates
sql-template-bench:
	$(CARGO) test $(ARGS) -p ebi-core --test templates template_benchmark -- --ignored --nocapture
.PHONY: signal-function-check signal-function-bench
signal-function-check:
	$(CARGO) clippy -p ebi-lang -p ebi-lsp --all-targets -- -D warnings
	$(CARGO) test -p ebi-lang --test signal_functions
	$(CARGO) test -p ebi-lsp
signal-function-bench:
	$(CARGO) test --release -p ebi-lang --test signal_functions signal_function_benchmark -- --ignored --nocapture
source-format-check:
	$(CARGO) clippy -p ebi-lang --all-targets -- -D warnings
	$(CARGO) test -p ebi-lang --test source_formatter
source-format-bench:
	$(CARGO) test -p ebi-lang --test source_formatter source_formatter_benchmark -- --ignored --nocapture
markup-check:
	$(CARGO) clippy -p ebi-lang -p ebi-render --all-targets -- -D warnings
	$(CARGO) test -p ebi-lang --test markup
	$(CARGO) test -p ebi-render --test markup
markup-bench:
	$(CARGO) run --release -p ebi-render --example markup

.PHONY: picking-check picking-bench
.PHONY: provenance-check provenance-bench
provenance-check:
	$(CARGO) test -p ebi-lang --test provenance
.PHONY: code-view-render-check
code-view-render-check:
	$(CARGO) test -p ebi-render --test code_view
provenance-bench:
	$(CARGO) test --release -p ebi-lang --test provenance provenance_lookup_and_reload_benchmark -- --ignored --nocapture
picking-check:
	$(CARGO) test -p ebi-render --test picking
picking-bench:
	$(CARGO) test --release -p ebi-render --test picking picking_benchmark -- --ignored --nocapture

.PHONY: code-view-check code-view-test code-view-bench
code-view-check:
	$(CARGO) clippy -p ebi-data -p ebi-lang -p ebi-render -p ebi-lsp --all-targets -- -D warnings
	$(MAKE) code-view-test
code-view-test:
	$(CARGO) test -p ebi-core -p ebi-data -p ebi-lang -p ebi-render --test code
code-view-bench:
	$(CARGO) test --release -p ebi-data -p ebi-lang -p ebi-render --test code code_view_benchmark -- --ignored --nocapture

.PHONY: runtime-watch-check
.PHONY: hot-reload-io-check hot-reload-memory-bench
hot-reload-io-check:
	$(CARGO) test -p ebi-core --test reactive reactive_edits_invalidate_only_reachable_elements_after_their_birth
	$(CARGO) test -p ebi-core --test list_views changed_signals_on_future_list_items_invalidate_the_mounted_view_only
	$(CARGO) test -p ebi-lang --test hot_reload_io
	$(CARGO) test -p ebi-runtime --lib watcher::tests
	$(CARGO) test -p ebi-runtime --test watching scalar_hot_edits_release_old_revisions_and_preserve_glyphs_and_prefix_frames
hot-reload-memory-bench:
	$(CARGO) test --release -p ebi-runtime --test watching scalar_hot_reload_memory_plateau_benchmark -- --ignored --nocapture
.PHONY: native-cache-check native-cache-bench
native-cache-check:
	$(CARGO) test -p ebi-render --test native_cache
native-cache-bench:
	$(CARGO) test --release -p ebi-render --test native_cache native_endpoint_benchmark -- --ignored --nocapture
.PHONY: reactive-label-check reactive-label-bench
.PHONY: code-transition-check code-transition-bench
.PHONY: font-budget-check
font-budget-check:
	$(CARGO) test -p ebi-core --test reactive font_
	$(CARGO) test -p ebi-lang --test font_budget
.PHONY: code-patch-check
code-patch-check:
	$(CARGO) test -p ebi-render --test code_patches
code-transition-check:
	$(CARGO) test -p ebi-data --test code_transitions
	$(CARGO) test -p ebi-data cursor_boundaries_keep_zwj_flags_and_combining_sequences_whole --lib
	$(CARGO) test -p ebi-data ordered_paths_ --lib
code-transition-bench:
	$(CARGO) test --release -p ebi-data --test code_transitions transition_benchmark -- --ignored --nocapture

.PHONY: code-gutter-check code-gutter-bench
code-gutter-check:
	$(CARGO) test -p ebi-render --test code_gutter
code-gutter-bench:
	$(CARGO) test --release -p ebi-render --test code_gutter gutter_benchmark -- --ignored --nocapture
reactive-label-check:
	$(CARGO) test -p ebi-lang --test reactive_labels
	$(CARGO) test -p ebi-render --test reactive_labels
reactive-label-bench:
	$(CARGO) test --release -p ebi-render --test reactive_labels reactive_label_benchmark -- --ignored --nocapture
runtime-watch-check:
	$(CARGO) test -p ebi-runtime --test watching

.PHONY: scrolling-check scrolling-test scrolling-bench
scrolling-check:
	$(CARGO) clippy -p ebi-core -p ebi-lang -p ebi-render --all-targets -- -D warnings
	$(MAKE) scrolling-test
scrolling-test:
	$(CARGO) test -p ebi-core --test scrollbar_geometry
	$(CARGO) test -p ebi-lang -p ebi-render --test scrolling
scrolling-bench:
	$(CARGO) test --release -p ebi-render --test scrolling scroll_benchmark -- --ignored --nocapture

.PHONY: literal-type-check
literal-type-check:
	$(CARGO) test -p ebi-lang --test literal_types
	$(CARGO) clippy -p ebi-core -p ebi-data -p ebi-lang --all-targets -- -D warnings

.PHONY: literal-validation-bench
literal-validation-bench:
	$(CARGO) test --release -p ebi-core --test literal_validation_benchmark -- --ignored --nocapture

.PHONY: parsed-cache-check
parsed-cache-check:
	$(CARGO) test -p ebi-lang --lib cache::parsed::tests

.PHONY: reactive-watch-check reactive-diff-bench
reactive-watch-check:
	$(CARGO) test -p ebi-core --test reactive changed_binding_visitor
	$(CARGO) test -p ebi-core --test list_views changed_signals_on_future
	$(CARGO) test -p ebi-lang --test reload
reactive-diff-bench:
	$(CARGO) test $(ARGS) -p ebi-core --test reactive reactive_binding_diff_benchmark -- --ignored --nocapture

.PHONY: integration-fixtures-check
integration-fixtures-check:
	$(CARGO) test -p ebi-core --test timed_values generic_state_never_weakens_property_expression_types_or_validation
	$(CARGO) test -p ebi-lang --test generics type_aliases_support_defaults_and_constraints
	$(CARGO) test -p ebi-lang --test scrolling overflow_errors_explain_required_container_and_dimensions

.PHONY: box-migration-check
box-migration-check:
	$(CARGO) test -p ebi-core --test reactive box_dimensions
	$(CARGO) test -p ebi-lang --test animation --test charts --test plots --test spring --no-fail-fast
	$(CARGO) test -p ebi-render --test frame_cache --test list_views --test picking --test plots --test rendering --no-fail-fast

.PHONY: perf-reload-check
perf-reload-check:
	$(CARGO) test -p ebi-runtime --lib watcher::tests::native_session_suffix_edits_preserve_prehashed_resources_and_execution_work

.PHONY: perf-reload-bench
perf-reload-bench:
	$(CARGO) test --release -p ebi-runtime --lib watcher::tests::cached_import_size_does_not_scale_hot_reload_like_rehashing -- --ignored --nocapture

.PHONY: performance-check
performance-check: perf-reload-check
	$(CARGO) test -p ebi-render --test performance
	$(CARGO) test -p ebi-lang --lib cache::parsed::tests
	$(CARGO) test -p ebi-runtime --test watching scalar_hot_edits_release_old_revisions_and_preserve_glyphs_and_prefix_frames

.PHONY: text-wrapping-check
text-wrapping-check:
	$(CARGO) clippy -p ebi-core -p ebi-data -p ebi-lang -p ebi-render --all-targets -- -D warnings
	$(CARGO) test -p ebi-core -p ebi-render --test text_wrapping
	$(CARGO) test -p ebi-data --lib code::view::

.PHONY: text-wrapping-bench
text-wrapping-bench:
	$(CARGO) test --release -p ebi-data --lib width_reflow_benchmark -- --ignored --nocapture

.PHONY: text-cow-check
text-cow-check:
	$(CARGO) test -p ebi-core --test reactive shared_geometry_text_and_language_values_charge_one_weakly_guarded_payload
	$(CARGO) test -p ebi-lang --test reactive_labels text_constructor_getter_and_setter_share_language_string_allocations

.PHONY: text-wrapping-integration-bench
text-wrapping-integration-bench:
	$(CARGO) test --release -p ebi-render --test text_wrapping codeview_frame_pipeline_benchmark -- --ignored --nocapture

.PHONY: code-range-core-check
code-range-core-check:
	$(CARGO) test -p ebi-core --test code_ranges
	$(CARGO) clippy -p ebi-core -p ebi-data --all-targets -- -D warnings

.PHONY: code-range-bench
.PHONY: code-range-check
code-range-check:
	$(CARGO) test -p ebi-lang --test code_ranges --test range_edits

code-range-bench:
	$(CARGO) test --release -p ebi-core --test code_ranges batched_unicode_range_resolution -- --ignored --nocapture
	$(CARGO) test --release -p ebi-lang --test code_ranges range_query_benchmark -- --ignored --nocapture

.PHONY: wrapped-token-check wrapped-token-bench
wrapped-token-check:
	$(CARGO) test -p ebi-data --lib long_wrapped
wrapped-token-bench:
	$(CARGO) test --release -p ebi-data --lib long_wrapped_token_scaling_benchmark -- --ignored --nocapture

.PHONY: guarded-runtime-check
guarded-runtime-check:
	$(CARGO) test -p ebi-lang --test guarded_runtime

.PHONY: guarded-runtime-bench
guarded-runtime-bench:
	$(CARGO) test --release -p ebi-lang --test guarded_runtime guarded_call_benchmark -- --ignored --nocapture

.PHONY: anonymous-functions-check anonymous-functions-test anonymous-functions-bench
anonymous-functions-check:
	$(CARGO) clippy -p ebi-lang --no-default-features --lib -- -D warnings
	$(MAKE) anonymous-functions-test
anonymous-functions-test:
	$(CARGO) test -p ebi-lang --no-default-features --test anonymous_functions
anonymous-functions-bench:
	$(CARGO) test -p ebi-lang --no-default-features --test anonymous_functions closure_reload_benchmark -- --ignored --nocapture

.PHONY: pure-functions-check pure-functions-test pure-functions-bench
pure-functions-check:
	$(CARGO) clippy -p ebi-lang --no-default-features --lib -- -D warnings
	$(MAKE) pure-functions-test
pure-functions-test:
	$(CARGO) test -p ebi-lang --no-default-features --test pure_functions
pure-functions-bench:
	$(CARGO) test -p ebi-lang --no-default-features --test pure_functions pure_call_benchmark -- --ignored --nocapture

.PHONY: element-animation-check element-animation-bench
element-animation-check:
	$(CARGO) clippy -p ebi-lang --all-targets -- -D warnings
	$(CARGO) test -p ebi-lang --test element_animation_methods --no-fail-fast
element-animation-bench:
	$(CARGO) test -p ebi-lang --test element_animation_methods method_reload_benchmark -- --ignored --nocapture

.PHONY: boolean-assertions-check
boolean-assertions-check:
	$(CARGO) clippy -p ebi-lang --no-default-features --lib -- -D warnings
	$(CARGO) test -p ebi-lang --no-default-features --test boolean_assertions --test pure_functions

.PHONY: gradient-utilities-check gradient-utilities-bench
gradient-utilities-check:
	$(CARGO) test -p ebi-lang --test gradient_utilities --test markup --no-fail-fast
	$(CARGO) clippy -p ebi-lang --lib -- -D warnings
gradient-utilities-bench:
	$(CARGO) test -p ebi-lang --test gradient_utilities gradient_utility_benchmark -- --ignored --nocapture

.PHONY: xml-completion-check xml-completion-bench
xml-completion-check:
	$(CARGO) clippy -p ebi-lsp --all-targets -- -D warnings
	$(CARGO) test -p ebi-lsp --lib text::tests
	$(CARGO) test -p ebi-lsp --test xml_completion
xml-completion-bench:
	$(CARGO) test -p ebi-lsp --lib indexed_offset_benchmark -- --ignored --nocapture
	$(CARGO) test -p ebi-lsp --test xml_completion xml_completion_benchmark -- --ignored --nocapture

.PHONY: animation-plans-check animation-plans-bench
animation-plans-check:
	$(CARGO) clippy -p ebi-core -p ebi-lang --no-default-features --lib -- -D warnings
	$(CARGO) test -p ebi-core --test animation_plan
	$(CARGO) test -p ebi-lang --no-default-features --test animation_plans
animation-plans-bench:
	$(CARGO) test --release -p ebi-core --test animation_plan temporal_layout_benchmark -- --ignored --nocapture
	$(CARGO) test --release -p ebi-lang --no-default-features --test animation_plans viewport_relayout_benchmark -- --ignored --nocapture

.PHONY: animation-plan-lifecycle-check animation-plan-lifecycle-bench
animation-plan-lifecycle-check:
	$(CARGO) clippy -p ebi-lang --no-default-features --lib -- -D warnings
	$(CARGO) test -p ebi-lang --no-default-features --test forever --test duration --test boolean_assertions
	$(CARGO) test -p ebi-lang --no-default-features --test animation_plans
	$(CARGO) check -p ebi-runtime -p ebi-cli
	$(CARGO) test -p ebi-cli --test commands inspect_exports_compiled_ir_without_expanding_unused_builder_dags
	$(CARGO) test -p ebi-lang --test forever reflow_rechecks_visual_contracts_with_the_canonical_native_text_resolver
	$(CARGO) test -p ebi-lang --lib font_tests::changing_native_font_epoch_invalidates_retained_text_prefixes
animation-plan-lifecycle-bench:
	$(CARGO) test --release -p ebi-lang --no-default-features --test forever reflow_reuses_builder_and_bounds_retained_revisions -- --ignored --nocapture
	$(CARGO) test --release -p ebi-lang --no-default-features --test forever unused_pure_callback_pipeline_benchmark -- --ignored --nocapture

.PHONY: temporal-index-check
temporal-index-check:
	$(CARGO) clippy -p ebi-core --lib -- -D warnings
	$(CARGO) test -p ebi-core --test time_map
	$(CARGO) test -p ebi-runtime --test watching temporal_viewports_reuse_the_pure_plan_and_preserve_indefinite_sources
.PHONY: temporal-index-bench
temporal-index-bench:
	$(CARGO) test --release -p ebi-core --test time_map compact_source_lookup_benchmark -- --ignored --nocapture

.PHONY: runtime-event-check runtime-event-bench
runtime-event-check:
	$(CARGO) clippy -p ebi-runtime --all-targets -- -D warnings
	$(CARGO) test -p ebi-runtime --lib
	$(CARGO) test -p ebi-runtime --test watching
runtime-event-bench:
	$(CARGO) test --release -p ebi-runtime --lib pending_event_benchmark -- --ignored --nocapture

.PHONY: visual-fixture-check
visual-fixture-check:
	$(CARGO) test -p ebi-lang --test absolute_layout --test code --test range_edits --test literal_types --test media --test reactive_labels --test reactive_vectors --test scrolling --test signal_functions --no-fail-fast

.PHONY: reactivity-fixture-check
reactivity-fixture-check:
	$(CARGO) test -p ebi-lang --test reactivity --no-fail-fast

.PHONY: voxel-camera-check voxel-camera-bench
voxel-camera-check:
	$(CARGO) test -p ebi-voxel --test camera_curves --test foliage
	$(CARGO) test -p ebi-lang --no-default-features --test camera_curves
voxel-camera-bench:
	$(CARGO) test --release -p ebi-voxel --test camera_curves camera_curve_lookup_benchmark -- --ignored --nocapture

.PHONY: curve-check curve-test curve-bench
curve-check:
	$(CARGO) clippy -p ebi-core -p ebi-lang --no-default-features --lib -- -D warnings
	$(MAKE) curve-test
curve-test:
	$(CARGO) test -p ebi-core --test keyframe_curves
	$(CARGO) test -p ebi-lang --no-default-features --test keyframe_curves --test camera_curves --test reactive_vectors
curve-bench:
	$(CARGO) test --release -p ebi-core --test keyframe_curves keyframe_curve_benchmark -- --ignored --nocapture

.PHONY: list-math-check list-math-bench
list-math-check:
	$(CARGO) test -p ebi-core --test numeric_lists --test timed_values
	$(CARGO) test -p ebi-data --no-default-features --test decoding
	$(CARGO) test -p ebi-lang --no-default-features --test math_types
	$(CARGO) clippy -p ebi-core -p ebi-data -p ebi-lang --no-default-features --lib --test numeric_lists --test timed_values --test decoding --test math_types -- -D warnings
list-math-bench:
	$(CARGO) test --release -p ebi-core --test numeric_lists nested_list_matrix_benchmark -- --ignored --nocapture
	$(CARGO) test --release -p ebi-data --no-default-features --test decoding npy_nested_list_streaming_benchmark -- --ignored --nocapture

.PHONY: curve-prefix-check curve-prefix-bench
curve-prefix-check:
	$(CARGO) test -p ebi-core --test keyframe_curves
	$(CARGO) test -p ebi-render --test frame_cache
curve-prefix-bench:
	$(CARGO) test --release -p ebi-core --test keyframe_curves keyframe_prefix_diff_benchmark -- --ignored --nocapture

.PHONY: voxel-valley-bench
voxel-valley-bench:
	$(CARGO) test --release -p ebi-cli --test voxel_performance actual_valley_same_process_gpu_benchmark -- --ignored --nocapture

.PHONY: voxel-atlas-check voxel-atlas-bench
voxel-atlas-check:
	$(CARGO) test -p ebi-voxel-render --lib resident::atlas
	$(CARGO) clippy -p ebi-voxel-render --lib -- -D warnings
voxel-atlas-bench:
	$(CARGO) test --release -p ebi-voxel-render --lib resident::atlas::tests::atlas_mip_generation_benchmark -- --ignored --nocapture

.PHONY: curve-inline-bench
curve-inline-bench:
	$(CARGO) test --release -p ebi-lang --no-default-features --test keyframe_curves inline_curve_compile_once_benchmark -- --ignored --nocapture

.PHONY: voxel-quality-bench
voxel-quality-bench:
	$(CARGO) test --release -p ebi-cli --test voxel_quality actual_valley_reconstruction_quality_benchmark -- --ignored --nocapture

.PHONY: voxel-texture-check voxel-texture-bench
voxel-texture-check:
	$(CARGO) clippy -p ebi-lang --no-default-features --lib --test voxel_textures --test texture_operations -- -D warnings
	$(CARGO) test -p ebi-lang --no-default-features --test voxel_textures --test texture_operations
	$(CARGO) test -p ebi-data --no-default-features --test textures
voxel-texture-bench:
	$(CARGO) test --release -p ebi-lang --no-default-features --test voxel_textures native_texture_generation_benchmark -- --ignored --nocapture
	$(CARGO) test --release -p ebi-lang --no-default-features --test texture_operations retained_texture_performance_benchmark -- --ignored --nocapture

.PHONY: texture-draw-bench
texture-draw-bench:
	$(CARGO) test --release -p ebi-lang --test media native_texture_drawing_performance_benchmark -- --ignored --nocapture

.PHONY: color-check color-bench
color-check:
	$(CARGO) clippy -p ebi-core --lib --test perceptual_colors -- -D warnings
	$(CARGO) clippy -p ebi-lang --no-default-features --lib --test perceptual_colors -- -D warnings
	$(CARGO) test -p ebi-core --test perceptual_colors
	$(CARGO) test -p ebi-lang --no-default-features --test perceptual_colors
color-bench:
	$(CARGO) test --release -p ebi-core --test perceptual_colors prepared_perceptual_ramp_benchmark -- --ignored --nocapture

WASM_BINDGEN ?= wasm-bindgen
WEB_TARGET_DIR ?= $(if $(CARGO_TARGET_DIR),$(CARGO_TARGET_DIR),target)
WEB_OUTPUT ?= $(WEB_TARGET_DIR)/web
WEB_PROFILE ?= release
WEB_PROFILE_DIR = $(if $(filter dev,$(WEB_PROFILE)),debug,$(WEB_PROFILE))

# The grammar crates need the same freestanding headers as Tree-sitter.
define web_cargo
	@headers=$$($(CARGO) metadata --locked --format-version 1 --filter-platform wasm32-unknown-unknown | bun -e 'import { dirname } from "node:path"; const { packages } = await Bun.stdin.json(); console.log(dirname(packages.find((pkg) => pkg.name === "tree-sitter-language").manifest_path) + "/wasm/include");') && \
	EBI_TREE_SITTER_HEADERS="$$headers" EBI_WEB_CC="$${CC_wasm32_unknown_unknown:-clang}" \
	CC_wasm32_unknown_unknown="$(CURDIR)/web/wasm-cc" $(CARGO) $(1) --target wasm32-unknown-unknown -p ebi-web
endef

.PHONY: web web-assets web-bindings web-check
web: web-bindings web-assets
web-assets:
	bun build web/playground.ts --target browser --format iife --outdir "$(WEB_OUTPUT)"
	cp web/index.html web/playground.css web/syntax.css examples/hello.ebi "$(WEB_OUTPUT)/"
web-bindings:
	$(call web_cargo,build --locked --profile "$(WEB_PROFILE)" --target-dir "$(WEB_TARGET_DIR)")
	mkdir -p "$(WEB_OUTPUT)"
	"$(WASM_BINDGEN)" --target web --remove-name-section --out-dir "$(WEB_OUTPUT)/pkg" "$(WEB_TARGET_DIR)/wasm32-unknown-unknown/$(WEB_PROFILE_DIR)/ebi_web.wasm"
	bun -e 'const wasm = Bun.file(Bun.argv[1]); await Bun.write(wasm.name + ".gz", Bun.gzipSync(await wasm.bytes()));' "$(WEB_OUTPUT)/pkg/ebi_web_bg.wasm"
web-check:
	@dependencies=$$($(CARGO) tree --locked --target wasm32-unknown-unknown -p ebi-web \
		--edges normal,build --prefix none --format '{p}') && \
	if printf '%s\n' "$$dependencies" | grep -Ei '^(gtk[0-9]*[- ]|pango[- ]|pangocairo[- ]|cairo[- ]|skia[- ])'; then \
		echo 'Native GUI dependencies in the Ebi WebAssembly runtime' >&2; exit 1; \
	fi
	$(call web_cargo,check --locked)
