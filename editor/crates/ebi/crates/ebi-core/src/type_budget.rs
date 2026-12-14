//! Charge semantic type expansion before cloning resolved schemas.
use crate::{Type, TypeBound};
use std::{collections::BTreeMap, mem::size_of};

pub fn charge(ty: &Type, remaining: &mut usize) -> Result<(), String> {
    charge_substitution(ty, &BTreeMap::new(), remaining)
}

pub fn charge_map(
    map: &BTreeMap<String, Type>,
    remaining: &mut usize,
    overflow: &str,
) -> Result<(), String> {
    for (name, ty) in map {
        charge(ty, remaining)?;
        *remaining = remaining
            .checked_sub(name.len() + size_of::<String>())
            .ok_or(overflow)?;
    }
    Ok(())
}

pub fn charge_substitution(
    ty: &Type,
    bindings: &BTreeMap<String, Type>,
    remaining: &mut usize,
) -> Result<(), String> {
    fn take(remaining: &mut usize, bytes: usize) -> Result<(), String> {
        *remaining = remaining
            .checked_sub(bytes)
            .ok_or("resolved type budget exceeded; simplify or split repeated nested schemas")?;
        Ok(())
    }
    fn walk(
        ty: &Type,
        remaining: &mut usize,
        bindings: &BTreeMap<String, Type>,
        depth: usize,
    ) -> Result<(), String> {
        if depth == 0 {
            return Err("resolved type nesting limit exceeded".into());
        }
        if let Type::Variable(name) | Type::BoundedVariable(name, _) = ty
            && let Some(actual) = bindings.get(name)
        {
            return walk(actual, remaining, &BTreeMap::new(), depth - 1);
        }
        take(remaining, size_of::<Type>())?;
        match ty {
            Type::DataFrame { groups, .. } => {
                for name in groups {
                    take(remaining, name.len() + size_of::<String>())?;
                }
            }
            Type::Union(alts) if alts.is_empty() => {
                return Err("a union type requires at least one alternative".into());
            }
            Type::Record(fields) => {
                for name in fields.keys() {
                    take(remaining, name.len() + size_of::<String>())?;
                }
            }
            Type::Enum { name, variants } => {
                take(remaining, name.len())?;
                for variant in variants.keys() {
                    take(remaining, variant.len())?;
                }
            }
            Type::Variable(name) => take(remaining, name.len())?,
            Type::StringLiteral(value) => take(remaining, value.len())?,
            Type::BoundedVariable(name, b) => {
                take(remaining, name.len())?;
                if let TypeBound::Type(ty) = b.as_ref() {
                    walk(ty, remaining, bindings, depth - 1)?;
                }
                return Ok(());
            }
            Type::Function(_) | Type::Overloaded(_) => {
                for sig in ty.signatures() {
                    for p in &sig.generics {
                        take(remaining, p.name.len())?;
                        if let Some(ty) = &p.default {
                            walk(ty, remaining, bindings, depth - 1)?;
                        }
                        if let Some(TypeBound::Type(ty)) = &p.constraint {
                            walk(ty, remaining, bindings, depth - 1)?;
                        }
                    }
                    for p in &sig.parameters {
                        take(remaining, p.name.len())?;
                        walk(&p.ty, remaining, bindings, depth - 1)?;
                    }
                    walk(&sig.result, remaining, bindings, depth - 1)?;
                }
                return Ok(());
            }
            _ => {}
        }
        ty.try_visit_children(&mut |child| walk(child, remaining, bindings, depth - 1))
    }
    walk(ty, remaining, bindings, 128)
}
