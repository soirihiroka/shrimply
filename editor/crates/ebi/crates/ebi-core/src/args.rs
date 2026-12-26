//! Compact typed extraction from named Ebi argument maps.
use crate::{Color, Element, Fraction, Number, Unit, Value, Vec2, math};
use imbl::OrdMap;
use std::sync::Arc;

macro_rules! arg_accessors {
    ($( $req:ident / $opt:ident $( / $or:ident )? -> $ty:ty : $conv:expr; )+) => {
        $(
            pub fn $req(&self, name: &str) -> Result<$ty, String> {
                ($conv)(self.req(name)?)
            }
            pub fn $opt(&self, name: &str) -> Result<Option<$ty>, String> {
                self.opt(name).map($conv).transpose()
            }
            $(
                pub fn $or(&self, name: &str, default: $ty) -> Result<$ty, String> {
                    Ok(self.$opt(name)?.unwrap_or(default))
                }
            )?
        )+
    };
}

#[derive(Clone, Copy)]
pub struct Args<'a> {
    pub map: &'a OrdMap<String, Value>,
    pub context: Option<&'static str>,
}

impl<'a> Args<'a> {
    pub fn new(map: &'a OrdMap<String, Value>) -> Self {
        Self { map, context: None }
    }

    pub fn named(map: &'a OrdMap<String, Value>, context: &'static str) -> Self {
        Self {
            map,
            context: Some(context),
        }
    }

    fn err(&self, name: &str, msg: &str) -> String {
        match self.context {
            Some(ctx) => format!("{ctx} {name} {msg}"),
            None => format!("{name} {msg}"),
        }
    }

    pub fn get(&self, name: &str) -> Option<&'a Value> {
        self.map.get(name)
    }

    pub fn opt(&self, name: &str) -> Option<&'a Value> {
        match self.map.get(name) {
            None | Some(Value::None) => None,
            Some(Value::Some(v)) => Some(v.as_ref()),
            Some(v) => Some(v),
        }
    }

    pub fn opt_some(&self, name: &str) -> Result<Option<&'a Value>, String> {
        match self.map.get(name) {
            None | Some(Value::None) => Ok(None),
            Some(Value::Some(v)) => Ok(Some(v.as_ref())),
            _ => Err(self.err(name, "requires an optional value")),
        }
    }

    pub fn req(&self, name: &str) -> Result<&'a Value, String> {
        self.map.get(name).ok_or_else(|| match self.context {
            Some(ctx) => format!("{ctx} requires '{name}'"),
            None => format!("missing argument '{name}'"),
        })
    }

    arg_accessors! {
        str / opt_str / str_or -> &'a str : Value::string;
        bool / opt_bool / bool_or -> bool : Value::boolean;
        number / opt_number -> Number : Value::number;
        f64 / opt_f64 / f64_or -> f64 : |v: &Value| math::to_f64(v.number()?.value);
        usize / opt_usize / usize_or -> usize : |v: &Value| v.number()?.usize();
        vec2 / opt_vec2 -> Vec2 : Value::vec2;
        list / opt_list -> &'a crate::Values : Value::list;
    }

    fn check_unit(&self, name: &str, v: &Value, unit: Unit) -> Result<Fraction, String> {
        let n = v.number()?;
        if n.unit != unit || !math::finite(&n.value) {
            return Err(self.err(name, &format!("requires a finite {unit:?}")));
        }
        Ok(n.value)
    }

    pub fn fraction(&self, name: &str, unit: Unit) -> Result<Fraction, String> {
        self.check_unit(name, self.req(name)?, unit)
    }

    pub fn f64_unit_or(&self, name: &str, unit: Unit, default: f64) -> Result<f64, String> {
        match self.opt(name) {
            None => Ok(default),
            Some(v) => math::to_f64(self.check_unit(name, v, unit)?),
        }
    }

    pub fn f64_in(&self, name: &str, min: f64, max: f64, default: f64) -> Result<f64, String> {
        let value = self.f64_unit_or(name, Unit::Number, default)?;
        if !value.is_finite() || !(min..=max).contains(&value) {
            return Err(self.err(name, &format!("must be in {min}..={max}")));
        }
        Ok(value)
    }

    pub fn positive_f64(&self, name: &str, default: f64) -> Result<f64, String> {
        let value = self.f64_or(name, default)?;
        if !value.is_finite() || value <= 0.0 {
            return Err(self.err(name, "must be finite and positive"));
        }
        Ok(value)
    }

    pub fn nonnegative_f64_unit(
        &self,
        name: &str,
        unit: Unit,
        default: f64,
    ) -> Result<f64, String> {
        let value = self.f64_unit_or(name, unit, default)?;
        if !value.is_finite() || value < 0.0 {
            return Err(self.err(name, "must be finite and nonnegative"));
        }
        Ok(value)
    }

    pub fn opt_usize_in(
        &self,
        name: &str,
        min: usize,
        max: usize,
    ) -> Result<Option<usize>, String> {
        let Some(value) = self.opt_usize(name)? else {
            return Ok(None);
        };
        if !(min..=max).contains(&value) {
            return Err(self.err(name, &format!("must be an integer between {min} and {max}")));
        }
        Ok(Some(value))
    }

    pub fn usize_in(
        &self,
        name: &str,
        min: usize,
        max: usize,
        default: usize,
    ) -> Result<usize, String> {
        Ok(self.opt_usize_in(name, min, max)?.unwrap_or(default))
    }

    pub fn color(&self, name: &str) -> Result<Color, String> {
        self.req(name)?.color().cloned()
    }

    pub fn color_or(&self, name: &str, default: &str) -> Result<Color, String> {
        match self.opt(name) {
            Some(v) => v.color().cloned(),
            None => Color::parse(default),
        }
    }

    pub fn texture(&self, name: &str) -> Result<&'a Arc<crate::math::texture::Texture>, String> {
        match self.req(name)? {
            Value::Texture(t) => Ok(t),
            _ => Err(self.err(name, "requires a Texture")),
        }
    }

    pub fn pair_f64(&self, name: &str, unit: Option<Unit>) -> Result<[f64; 2], String> {
        let (out, actual) = self.req(name)?.fixed_vector::<2>()?;
        if unit.is_some_and(|u| actual != u) {
            return Err(self.err(name, "has incompatible units"));
        }
        Ok(out)
    }

    pub fn element(&self, name: &str) -> Result<&'a Arc<Element>, String> {
        self.req(name)?.element()
    }

    pub fn elements(&self, name: &str) -> Result<Vec<Arc<Element>>, String> {
        match self.req(name)? {
            Value::Element(e) => Ok(vec![e.clone()]),
            Value::List(list) => list.values.iter().map(|v| v.element().cloned()).collect(),
            _ => Err(self.err(name, "requires an Element or List<Element>")),
        }
    }

    pub fn fields(&self, name: &str) -> Result<&'a OrdMap<String, Value>, String> {
        self.req(name)?.fields()
    }

    pub fn arc_str(&self, name: &str) -> Result<Arc<str>, String> {
        match self.req(name)? {
            Value::String(s) => Ok(s.clone()),
            _ => Err(self.err(name, "must be String")),
        }
    }

    pub fn enum_or<E: crate::NativeEnum>(&self, name: &str, default: E) -> Result<E, String> {
        match self.get(name) {
            Some(Value::Variant { tag, .. }) => E::from_name(tag),
            None => Ok(default),
            _ => Err(format!("{name} requires a {} enum case", E::NAME)),
        }
    }

    pub fn opt_parsed<T>(
        &self,
        name: &str,
        parse: fn(&str) -> Result<T, String>,
    ) -> Result<Option<T>, String> {
        self.opt_str(name)?.map(parse).transpose()
    }

    pub fn parsed<T>(
        &self,
        name: &str,
        default: T,
        parse: fn(&str) -> Result<T, String>,
    ) -> Result<T, String> {
        Ok(self.opt_parsed(name, parse)?.unwrap_or(default))
    }
}
