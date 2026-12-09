use crate::{
    native::{self, required},
    prelude::{Builtin, Execution, parameter},
};
use ebi_core::{Fraction, ListLength, Number, Type, TypeBound, Unit, Value, math};
use imbl::OrdMap;
use std::sync::OnceLock;

pub(crate) fn register(out: &mut Vec<Builtin>) {
    out.push(Builtin::pure(
        "Random",
        "Construct an indexed random source. The same seed and index always give the same sample.",
        vec![parameter("seed", Type::Numeric(Unit::Number), false)],
        Type::Random,
        |_, args, _| Ok(Value::Random(seed(args, "seed")?)),
    ));
}

pub(crate) fn methods() -> &'static [Builtin] {
    static METHODS: OnceLock<[Builtin; 4]> = OnceLock::new();
    METHODS.get_or_init(|| {
        let number = Type::Numeric(Unit::Number);
        let numeric = math::functions::Domain::Numeric.argument_type();
        let method = |name, documentation, parameters: Vec<_>, result| {
            let mut inputs = vec![
                parameter("random", Type::Random, true),
                parameter("index", number.clone(), true),
            ];
            inputs.extend(parameters);
            Builtin::pure(name, documentation, inputs, result, execute)
        };
        let bounds = |ty: Type, required| {
            vec![
                parameter("min", ty.clone(), required),
                parameter("max", ty, required),
            ]
        };
        let mut sample = method(
            "Random.number",
            "Sample a number in [min, max). Defaults to [0, 1). Bounds with matching units preserve that unit.",
            bounds(numeric.clone(), false),
            numeric,
        );
        sample.check = |_, actuals| {
            match (bound_unit(&actuals[2]), bound_unit(&actuals[3])) {
                (Some(min), Some(max)) if min == max => Ok(Type::Numeric(min)),
                _ => Err("random bounds must have matching numeric units".into()),
            }
        };
        let mut choose = method(
            "Random.choose",
            "Pick an item from a nonempty List or Array at the given random index.",
            vec![parameter(
                "items",
                Type::Union(vec![
                    Type::List(Box::new(Type::Unknown), ListLength::Unknown),
                    Type::Array(Box::new(Type::Unknown)),
                ]),
                true,
            )],
            Type::Unknown,
        );
        choose.execute = Execution::Access(execute);
        choose.check = |_, actuals| item_type(&actuals[2]);
        [
            sample,
            method(
                "Random.integer",
                "Sample an integer in [min, max). Both bounds must be integers.",
                bounds(number.clone(), true),
                number.clone(),
            ),
            method(
                "Random.chance",
                "Sample a Boolean with the given probability of true, from 0 to 1.",
                vec![parameter("probability", number.clone(), true)],
                Type::Bool,
            ),
            choose,
        ]
    })
}

fn bound_unit(ty: &Type) -> Option<Unit> {
    match ty {
        Type::Unit => Some(Unit::Number),
        Type::BoundedVariable(_, bound) if let TypeBound::Type(ty) = bound.as_ref() => {
            bound_unit(ty)
        }
        Type::Union(types) => {
            let (first, rest) = types.split_first()?;
            let unit = bound_unit(first)?;
            rest.iter()
                .all(|ty| bound_unit(ty) == Some(unit))
                .then_some(unit)
        }
        _ => math::operations::scalar_unit(ty),
    }
}

fn item_type(collection: &Type) -> Result<Type, String> {
    match collection {
        Type::List(item, _) | Type::Array(item) => Ok(item.as_ref().clone()),
        Type::BoundedVariable(_, bound) if let TypeBound::Type(ty) = bound.as_ref() => {
            item_type(ty)
        }
        Type::Union(types) => {
            Type::union(types.iter().map(item_type).collect::<Result<Vec<_>, _>>()?)
        }
        _ => Err("Random.choose requires a List or Array".into()),
    }
}

pub(crate) fn seed(args: &OrdMap<String, Value>, name: &str) -> Result<u64, String> {
    args.get(name)
        .map(|value| value.number()?.u64())
        .unwrap_or(Ok(0))
}

fn execute(
    name: &str,
    args: &OrdMap<String, Value>,
    _: native::Context<'_>,
) -> Result<Value, String> {
    let Value::Random(seed) = required(args, "random")? else {
        return Err("random receiver requires Random(seed=...)".into());
    };
    let sample = sample(*seed, required(args, "index")?.number()?.u64()?);
    let bound = |name, default| {
        args.get(name)
            .map(Value::number)
            .unwrap_or_else(|| Ok(Number::scalar(default)))
    };
    match name {
        "Random.number" => number(sample, bound("min", 0)?, bound("max", 1)?).map(Value::Number),
        "Random.integer" => integer(
            sample,
            required(args, "min")?.number()?.value,
            required(args, "max")?.number()?.value,
        )
        .map(Value::Number),
        "Random.chance" => {
            chance(sample, required(args, "probability")?.number()?.value).map(Value::Bool)
        }
        "Random.choose" => {
            let items = required(args, "items")?.list()?;
            let index = index(sample, items.len() as u64) as usize;
            items
                .get(index)
                .cloned()
                .ok_or_else(|| "Random.choose requires a nonempty List or Array".into())
        }
        _ => unreachable!("registered random method"),
    }
}

const SAMPLE_BITS: u32 = 53;
const SAMPLE_COUNT: u64 = 1 << SAMPLE_BITS;

fn sample(seed: u64, index: u64) -> u64 {
    fn mix(mut value: u64) -> u64 {
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }
    mix(seed ^ mix(index.wrapping_add(0x9e37_79b9_7f4a_7c15))) >> (u64::BITS - SAMPLE_BITS)
}

fn index(sample: u64, len: u64) -> u64 {
    ((u128::from(sample) * u128::from(len)) / u128::from(SAMPLE_COUNT)) as u64
}

fn number(sample: u64, min: Number, max: Number) -> Result<Number, String> {
    if min.unit != max.unit {
        return Err("random bounds must have matching numeric units".into());
    }
    range(min.value, max.value)?;
    // Quantize progress before interpolation to leave room for further exact arithmetic.
    const STEPS: u64 = 1_000_000_000;
    Ok(Number {
        value: math::lerp(
            min.value,
            max.value,
            Fraction::new(index(sample, STEPS), STEPS),
        )?,
        unit: min.unit,
    })
}

fn integer(sample: u64, min: Fraction, max: Fraction) -> Result<Number, String> {
    range(min, max)?;
    if min.fract() != Fraction::from(0) || max.fract() != Fraction::from(0) {
        return Err("random integer bounds must be integers".into());
    }
    let limit = Fraction::from(SAMPLE_COUNT);
    if min < -limit || max > limit || max - min > limit {
        return Err("random integer bounds and their range must not exceed 2^53".into());
    }
    let min = i64::try_from(min).expect("bounded integer");
    let max = i64::try_from(max).expect("bounded integer");
    Ok(Number::scalar(
        min + index(sample, min.abs_diff(max)) as i64,
    ))
}

fn chance(sample: u64, probability: Fraction) -> Result<bool, String> {
    if !(Fraction::from(0)..=Fraction::from(1)).contains(&probability) {
        return Err("random probability must be within 0..=1".into());
    }
    Ok(Fraction::new(sample, SAMPLE_COUNT) < probability)
}

fn range(min: Fraction, max: Fraction) -> Result<(), String> {
    if !math::finite(&min) || !math::finite(&max) || min >= max {
        return Err("random range requires finite min < max; max is exclusive".into());
    }
    Ok(())
}
