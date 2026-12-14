//! Compact typed extraction from named Ebi argument maps.
use crate::{Color, Element, Fraction, Number, Unit, Value, Vec2, math};
use imbl::OrdMap;
use std::sync::Arc;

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

    pub fn str(&self, name: &str) -> Result<&'a str, String> {
        self.req(name)?.string()
    }

    pub fn opt_str(&self, name: &str) -> Result<Option<&'a str>, String> {
        self.opt(name).map(Value::string).transpose()
    }

    pub fn str_or(&self, name: &str, default: &'a str) -> Result<&'a str, String> {
        Ok(self.opt_str(name)?.unwrap_or(default))
    }

    pub fn bool(&self, name: &str) -> Result<bool, String> {
        self.req(name)?.boolean()
    }

    pub fn opt_bool(&self, name: &str) -> Result<Option<bool>, String> {
        self.opt(name).map(Value::boolean).transpose()
    }

    pub fn bool_or(&self, name: &str, default: bool) -> Result<bool, String> {
        Ok(self.opt_bool(name)?.unwrap_or(default))
    }

    pub fn number(&self, name: &str) -> Result<Number, String> {
        self.req(name)?.number()
    }

    pub fn opt_number(&self, name: &str) -> Result<Option<Number>, String> {
        self.opt(name).map(Value::number).transpose()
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

    pub fn f64(&self, name: &str) -> Result<f64, String> {
        math::to_f64(self.number(name)?.value)
    }

    pub fn opt_f64(&self, name: &str) -> Result<Option<f64>, String> {
        self.opt(name)
            .map(|v| math::to_f64(v.number()?.value))
            .transpose()
    }

    pub fn f64_or(&self, name: &str, default: f64) -> Result<f64, String> {
        Ok(self.opt_f64(name)?.unwrap_or(default))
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

    pub fn usize(&self, name: &str) -> Result<usize, String> {
        self.number(name)?.usize()
    }

    pub fn opt_usize(&self, name: &str) -> Result<Option<usize>, String> {
        self.opt(name).map(|v| v.number()?.usize()).transpose()
    }

    pub fn usize_or(&self, name: &str, default: usize) -> Result<usize, String> {
        Ok(self.opt_usize(name)?.unwrap_or(default))
    }

    pub fn usize_in(
        &self,
        name: &str,
        min: usize,
        max: usize,
        default: usize,
    ) -> Result<usize, String> {
        let value = self.usize_or(name, default)?;
        if !(min..=max).contains(&value) {
            return Err(self.err(name, &format!("must be an integer between {min} and {max}")));
        }
        Ok(value)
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
        let list = self.list(name)?;
        if list.len() != 2 {
            return Err(self.err(name, "requires a List of 2 numbers"));
        }
        let mut out = [0.0; 2];
        for (slot, item) in out.iter_mut().zip(list.iter()) {
            let n = item.number()?;
            if unit.is_some_and(|u| n.unit != u) {
                return Err(self.err(name, "has incompatible units"));
            }
            *slot = math::to_f64(n.value)?;
        }
        Ok(out)
    }

    pub fn vec2(&self, name: &str) -> Result<Vec2, String> {
        self.req(name)?.vec2()
    }

    pub fn opt_vec2(&self, name: &str) -> Result<Option<Vec2>, String> {
        self.opt(name).map(Value::vec2).transpose()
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

    pub fn list(&self, name: &str) -> Result<&'a crate::Values, String> {
        self.req(name)?.list()
    }

    pub fn opt_list(&self, name: &str) -> Result<Option<&'a crate::Values>, String> {
        self.opt(name).map(Value::list).transpose()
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
