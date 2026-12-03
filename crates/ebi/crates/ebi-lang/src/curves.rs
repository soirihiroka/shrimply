//! Curve declarations come from the same operation schema as retained evaluation.
use crate::{native::configuration_builtin, prelude::Builtin};
use ebi_core::{Type, code::values::Native, curve::native::Op};

pub(crate) fn register(out: &mut Vec<Builtin>) {
    out.extend(
        Op::all()
            .filter(|op| !op.is_method())
            .map(|op| configuration_builtin(Native::Curve(op))),
    );
}

pub(crate) fn methods() -> &'static [Builtin] {
    static METHODS: std::sync::OnceLock<Vec<Builtin>> = std::sync::OnceLock::new();
    METHODS.get_or_init(|| {
        Op::all()
            .filter(|op| op.is_method())
            .map(|op| {
                let mut method = configuration_builtin(Native::Curve(op));
                crate::prelude::finalize(&mut method);
                method
            })
            .collect()
    })
}

pub(crate) fn methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    methods()
        .iter()
        .filter(move |method| method.parameters[0].ty.accepts(receiver))
}
