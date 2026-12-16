//! Route retained plots only to the chart registry, with the same kernels and
//! checked argument schema as the initial scene.
use super::*;
use crate::prelude::{Execution, builtin};
use ebi_core::reactive::{
    ReactiveGraph,
    chart::{self, Chart as Plan},
};

pub(super) fn register(out: &mut [Builtin]) {
    chart::install(chart::Backend { check, evaluate });
    for builtin in out {
        builtin.chart = true;
    }
}

fn kernel(name: &str) -> Result<&'static Builtin, String> {
    builtin(name)
        .filter(|b| b.chart)
        .ok_or_else(|| format!("unknown retained plot '{name}'"))
}

fn check(plan: &Plan, graph: &ReactiveGraph) -> Result<Type, String> {
    let builtin = kernel(&plan.name)?;
    let mut count = 0;
    for p in &builtin.parameters {
        let callback = matches!(p.name, "function" | "bounded_function");
        let nodes = if callback {
            &plan.callbacks
        } else {
            &plan.arguments
        };
        if let Some(&id) = nodes.get(p.name) {
            let actual = graph.node_type(id).ok_or("missing chart input")?;
            let valid = if callback {
                graph::callback(builtin.name).is_some_and(|(_, ty)| ty.accepts(actual))
            } else {
                p.ty.accepts(actual)
            };
            if !valid {
                return Err(format!(
                    "invalid retained {}.{} input {actual}",
                    plan.name, p.name
                ));
            }
            count += 1;
        } else if p.required {
            return Err(format!("{} requires {}", plan.name, p.name));
        }
    }
    if count != plan.arguments.len() + plan.callbacks.len() {
        return Err(format!("unexpected retained {} arguments", plan.name));
    }
    Ok(builtin.result.clone())
}

fn evaluate(
    plan: &Plan,
    mut args: OrdMap<String, Value>,
    sample: &mut chart::Sample<'_>,
) -> Result<(Value, u64), String> {
    let builtin = kernel(&plan.name)?;
    let evaluate = match builtin.execute {
        Execution::Plot { .. } => {
            for key in plan.callbacks.keys() {
                args.insert(key.clone(), Value::String(key.as_str().into()));
            }
            let samples = graph::sample(builtin.name, &args, |key, input| {
                sample(key.string()?, input)
            })?;
            args.insert("sampled".to_owned(), samples);
            graph::evaluate
        }
        Execution::Native(f) => f,
        _ => return Err(format!("{} is not a pure chart kernel", plan.name)),
    };
    let limits = crate::Limits {
        max_elements: plan.max_elements.min(crate::Limits::default().max_elements),
        max_iterations: plan.max_iterations,
        max_native_work: plan.max_work,
        data: ebi_data::Limits {
            max_bytes: plan.max_bytes.min(reactive::MAX_REACTIVE_BYTES),
            max_values: plan.max_values.min(ebi_data::Limits::default().max_values),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut work = 0;
    let mut remaining = limits.data.max_bytes;
    let result = evaluate(
        builtin.name,
        &args,
        Context {
            module: "",
            identity: &[],
            span: Span::default(),
            animation: &mut Animation::default(),
            cursor: &mut Fraction::from(0),
            limits: &limits,
            retained_bytes: &mut remaining,
            duration: Fraction::from(0),
            easing: Easing::default(),
            cycle: None,
            clip: None,
            list_edit: &mut None,
            created: &mut Vec::new(),
            native_work: &mut work,
            remaining_work: plan.max_work,
        },
    )?;
    Ok((result, work))
}
