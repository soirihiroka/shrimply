use super::*;
use ebi_core::code::view::{RangeOrigin, SourceIndex, State, source_revision};
use std::collections::BTreeSet;

pub(super) fn execute(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let Some(Value::Element(view)) = args.get("view") else {
        return Err("code operation requires view=CodeView(...)".into());
    };
    let Geometry::Code {
        document: original,
        options,
        ..
    } = view.geometry.as_ref()
    else {
        return Err(format!(
            "'{}' is not a CodeView; use CodeView(src=\"file.py\")",
            view.id
        ));
    };
    math::temporal::writer_end(*context.cursor, context.duration)?;
    let Some(interval) = (math::temporal::Window {
        cycle: context.cycle,
        clip: context.clip,
    })
    .interval(*context.cursor, context.duration)?
    else {
        return Ok(Value::Unit);
    };
    let start = interval.start;
    let end = interval.end;
    let mut state = if let Some(state) = context.animation.code_views.get(&view.id) {
        state.as_ref().clone()
    } else {
        if context.animation.find(&view.id).is_none() {
            context.animation.add(view.as_ref().clone(), start)?;
        }
        State {
            document: original.clone(),
            options: options.clone(),
            folded: imbl::OrdSet::new(),
            selection: Arc::from([]),
            end: start,
            events: Default::default(),
        }
    };
    if state.events.values().next_back().is_some_and(|event| {
        event
            .interpolation
            .is_some_and(|(_, natural_end)| natural_end > event.end)
            && start >= event.end
    }) {
        return Err("previous CodeView transition was clipped before completion; finish it or start from a new CodeView snapshot".into());
    }
    if state.events.values().next_back().is_some_and(|event| {
        event.cycle.is_some_and(|previous| {
            Some(previous) != context.cycle && previous.until().is_none_or(|until| until > start)
        })
    }) {
        return Err(format!(
            "{name}: CodeView already has a repeat forever writer; use a separate view or a finite animation"
        ));
    }
    if start < state.end {
        return Err(format!(
            "{name}: CodeView '{}' already has a pending edit ending at {}s; sequence edits or use separate views",
            view.id, state.end
        ));
    }
    let writes_code = matches!(
        name,
        "CodeView.patch" | "CodeView.substitute" | "CodeView.vim"
    );
    let signal_code = context
        .animation
        .reactive
        .binding(&view.id, Property::Code)
        .is_some();
    let require_writable = || {
        if signal_code {
            Err(format!(
                "{name} cannot also write signal-controlled code; assign the mutable Code source instead"
            ))
        } else {
            Ok(())
        }
    };
    if writes_code && name != "CodeView.vim" {
        require_writable()?;
    }
    if name == "CodeView.style"
        && let Some((argument, _)) =
            ebi_core::code::view::INPUTS
                .iter()
                .find(|(argument, property)| {
                    args.contains_key(*argument)
                        && context
                            .animation
                            .reactive
                            .binding(&view.id, *property)
                            .is_some()
                })
    {
        return Err(format!(
            "CodeView.style cannot also write signal-controlled {argument}; change the corresponding mutable signal input"
        ));
    }
    let current = sample_document(view, state.document.clone(), &context)?;
    if !Arc::ptr_eq(&current, &state.document) {
        state.document = current;
        state.selection = Arc::from([]);
    }
    let before = state.snapshot();
    match name {
        "CodeView.patch" | "CodeView.substitute" | "CodeView.vim" => {
            let mut visual = None;
            let document = match name {
                "CodeView.patch" => {
                    let bytes = args
                        .get("code")
                        .map(Value::string)
                        .transpose()?
                        .map(str::len)
                        .or_else(|| {
                            args.get("to")
                                .and_then(|value| document(value).ok())
                                .map(|document| document.text.len())
                        })
                        .unwrap_or(0);
                    context.charge_work(state.document.text.len().saturating_add(bytes))?;
                    patch_edit::apply(&state.document, args, &view.id)?
                }
                "CodeView.substitute" => {
                    commands::substitute(&state.document, args, &view.id, &mut context)?
                }
                _ => {
                    let (document, selection) =
                        commands::vim(&state.document, args, &view.id, &mut context)?;
                    visual = selection;
                    document
                }
            };
            if document.text != state.document.text
                || document.language != state.document.language
                || document.path != state.document.path
            {
                require_writable()?;
                context.charge_work(document.text.len())?;
                state.document = Arc::new(syntax::parse(document)?);
                context.created.push(Value::Code(state.document.clone()));
                let valid: BTreeSet<_> = state
                    .document
                    .scopes
                    .iter()
                    .map(|scope| scope.id.clone())
                    .collect();
                state.folded = state
                    .folded
                    .iter()
                    .filter(|scope| valid.contains(*scope))
                    .cloned()
                    .collect();
                // Existing ranges refer to a particular source revision.
                state.selection = Arc::from([]);
                Arc::make_mut(&mut state.options)
                    .spans
                    .retain(|span| span.range.origin.is_none());
            }
            if name == "CodeView.vim" {
                state.selection = if let Some(visual) = visual {
                    let origin = Arc::new(RangeOrigin {
                        owner: view.id.as_str().into(),
                        revision: source_revision(&state.document),
                        scope_id: None,
                    });
                    vec![SourceIndex::new(&state.document.text).range(visual, Some(origin))?].into()
                } else {
                    Arc::from([])
                };
            }
        }
        "CodeView.select" => {
            if let Some(value) = args.get("ranges") {
                context.created.push(value.clone());
            }
            let selection: Vec<Range> = args
                .get("ranges")
                .map(|value| value.list()?.iter().map(range).collect())
                .transpose()?
                .unwrap_or_default();
            ebi_core::code::view::validate_ranges(&view.id, &state.document, &selection)?;
            state.selection = selection.into();
        }
        "CodeView.style" => {
            let mut options = state.options.as_ref().clone();
            if let Some(value) = args.get("spans") {
                context.created.push(value.clone());
                options.spans = spans(value)?;
            }
            if let Some(value) = args.get("theme") {
                context.created.push(value.clone());
                options.theme = Arc::new(theme(value)?);
            }
            if let Some(value) = args.get("line_numbers") {
                options.line_numbers = value.boolean()?;
            }
            if let Some(value) = args.get("scope_indicators") {
                options.scope_indicators = value.boolean()?;
            }
            ebi_core::code::view::validate_ranges(
                &view.id,
                &state.document,
                &options
                    .spans
                    .iter()
                    .map(|span| span.range.clone())
                    .collect::<Vec<_>>(),
            )?;
            state.options = Arc::new(options);
        }
        "CodeView.fold" | "CodeView.unfold" => {
            let selected = range(args.get("range").ok_or("fold/unfold requires range=; select one with view.range(name=...) or view.range(line=...)")?)?;
            let scope = selectors::fold_target(&state.document, &view.id, &selected)?;
            if name == "CodeView.fold"
                && scope.hidden_end_line(&state.document.text)? <= scope.start_line
            {
                return Err(format!(
                    "cannot fold '{}': no complete body lines can be hidden because its closing line contains other source; put the sibling declaration on a separate line",
                    scope.label
                ));
            }
            let id = scope.id.clone();
            if name == "CodeView.fold" {
                if !state.folded.contains(&id) {
                    context.created.push(Value::String(id.clone()));
                }
                state.folded.insert(id);
            } else {
                state.folded.remove(&id);
            }
        }
        _ => return Err(format!("unknown code operation '{name}'")),
    }
    let animation = if writes_code {
        ebi_core::code::view::PatchAnimation::parse(
            args.get("animation")
                .map(Value::string)
                .transpose()?
                .unwrap_or("morph"),
        )?
    } else {
        ebi_core::code::view::PatchAnimation::Morph
    };
    let after = state.snapshot();
    if before == after {
        // Temporal layout retains the plan's extent without a duplicate presentation event.
        context.created.clear();
        return Ok(Value::Unit);
    }
    let selection_bytes = if Arc::ptr_eq(&before.selection, &after.selection) {
        0
    } else {
        after
            .selection
            .len()
            .saturating_mul(std::mem::size_of::<Range>())
    };
    let options_bytes = if Arc::ptr_eq(&before.options, &after.options) {
        0
    } else {
        std::mem::size_of::<Options>().saturating_add(
            after
                .options
                .spans
                .capacity()
                .saturating_mul(std::mem::size_of::<ebi_core::code::view::Override>()),
        )
    };
    let buffers = selection_bytes.saturating_add(options_bytes);
    let metadata = State::event_metadata_bytes()
        .saturating_add(buffers)
        .saturating_add(if context.animation.code_views.contains_key(&view.id) {
            0
        } else {
            std::mem::size_of::<State>()
                + view.id.len()
                + std::mem::size_of::<(String, Arc<State>)>()
        });
    *context.retained_bytes = context.retained_bytes.checked_sub(metadata)
        .ok_or("CodeView timeline metadata exceeds the configured retained-data byte budget; reduce changed edits or increase the host budget")?;
    state.events.insert(
        start,
        ebi_core::code::view::PresentationEvent {
            cycle: interval.cycle,
            interpolation: interval.interpolation,
            start,
            end,
            easing: context.easing,
            animation,
            from: before,
            to: after,
        },
    );
    state.end = end;
    context
        .animation
        .code_views
        .insert(view.id.clone(), Arc::new(state));
    Ok(Value::Unit)
}
