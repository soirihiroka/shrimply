use crate::{
    native::Context,
    native_types,
    prelude::{Builtin, Execution, Parameter},
};
use ebi_core::{Type, Value};
use std::sync::Arc;

pub(crate) fn expected(ty: Option<&Type>) -> bool {
    match ty {
        Some(Type::Template) => true,
        Some(Type::Union(types)) => {
            !types.contains(&Type::String) && types.iter().any(|ty| expected(Some(ty)))
        }
        _ => false,
    }
}
pub(crate) fn register(output: &mut Vec<Builtin>) {
    for (name, documentation, parameter, ty, result) in [
        (
            "Sql",
            "Build a SQL query from a template with bound values.",
            "template",
            Type::Template,
            Type::Sql,
        ),
        (
            "SqlIdent",
            "Quote an identifier for safe insertion as a SQL identifier.",
            "name",
            Type::String,
            Type::SqlIdent,
        ),
    ] {
        output.push(Builtin {
            name,
            documentation,
            parameters: vec![Parameter {
                name: parameter,
                ty,
                required: true,
            }],
            result,
            state_effect: false,
            timing: Default::default(),
            content: Default::default(),
            execute: Execution::Access(execute),
            check: native_types::fixed,
        });
    }
}
fn execute(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    context: Context<'_>,
) -> Result<Value, String> {
    match name {
        "Sql" => {
            let Some(Value::Template(template)) = args.get("template") else {
                return Err("Sql requires a structured Template; pass a quoted literal or annotate a reusable value as Template".into());
            };
            ebi_core::sql::Sql::compile(
                template,
                context.limits.data.max_bytes,
                context.limits.data.max_values,
            )
            .map(|sql| Value::Sql(Arc::new(sql)))
        }
        "SqlIdent" => {
            ebi_core::sql::identifier(args.get("name").ok_or("SqlIdent requires name")?.string()?)
                .map(Value::SqlIdent)
        }
        _ => Err("unknown template constructor".into()),
    }
}
