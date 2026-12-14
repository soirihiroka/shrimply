use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, Ident, Token, parse_macro_input, punctuated::Punctuated};

/// Combo derive attribute for serialized model enums.
///
/// Default derives: `Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize`
/// plus `#[serde(rename_all = "snake_case")]`.
///
/// Optional flags inside `#[model_enum(...)]`:
/// - `display`: adds `strum::Display, strum::EnumIter`
/// - `schema`: adds `schemars::JsonSchema`
/// - `hash`: adds `Hash`
/// - `no_default`: omits `Default`
/// - `kebab`: uses `rename_all = "kebab-case"` instead of `"snake_case"`
#[proc_macro_attribute]
pub fn model_enum(attr: TokenStream, item: TokenStream) -> TokenStream {
    let flags = parse_macro_input!(attr with Punctuated::<Ident, Token![,]>::parse_terminated);
    let item: proc_macro2::TokenStream = item.into();

    let mut default = true;
    let mut copy = true;
    let mut hash = false;
    let mut ord = false;
    let mut display = false;
    let mut schema = false;
    let mut rename = "snake_case";

    for flag in flags {
        match flag.to_string().as_str() {
            "no_default" => default = false,
            "no_copy" => copy = false,
            "hash" => hash = true,
            "ord" => ord = true,
            "display" => display = true,
            "schema" => schema = true,
            "kebab" => rename = "kebab-case",
            other => {
                return syn::Error::new(flag.span(), format!("unknown model_enum flag `{other}`"))
                    .to_compile_error()
                    .into();
            }
        }
    }

    let mut derives = vec![
        quote!(Clone),
        quote!(Debug),
        quote!(Eq),
        quote!(PartialEq),
        quote!(serde::Serialize),
        quote!(serde::Deserialize),
    ];
    if copy {
        derives.push(quote!(Copy));
    }
    if default {
        derives.push(quote!(Default));
    }
    if hash {
        derives.push(quote!(Hash));
    }
    if ord {
        derives.push(quote!(Ord));
        derives.push(quote!(PartialOrd));
    }
    if display {
        derives.push(quote!(strum::Display));
        derives.push(quote!(strum::EnumIter));
    }
    if schema {
        derives.push(quote!(schemars::JsonSchema));
    }

    quote! {
        #[derive(#(#derives),*)]
        #[serde(rename_all = #rename)]
        #item
    }
    .into()
}

#[derive(Default)]
struct FieldAttr {
    skip: bool,
    id: bool,
}

fn parse_field_attr(attrs: &[syn::Attribute]) -> syn::Result<FieldAttr> {
    let mut out = FieldAttr::default();
    for attr in attrs {
        if !attr.path().is_ident("timeline") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("skip") {
                out.skip = true;
                Ok(())
            } else if meta.path.is_ident("id") {
                out.id = true;
                Ok(())
            } else {
                Err(meta.error("expected `skip` or `id`"))
            }
        })?;
    }
    Ok(out)
}

/// Automatically implements `VisitTimelines` for structs and enums.
///
/// Use `#[timeline(skip)]` on fields or enum variants that do not contain timelines,
/// and `#[timeline(id)]` on `Uuid` identifier fields.
#[proc_macro_derive(VisitTimelines, attributes(timeline))]
pub fn derive_visit_timelines(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let (visit_body, visit_mut_body) = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => {
                let mut imm = Vec::new();
                let mut muts = Vec::new();
                for field in &fields.named {
                    let attr = match parse_field_attr(&field.attrs) {
                        Ok(a) => a,
                        Err(e) => return e.to_compile_error().into(),
                    };
                    if attr.skip {
                        continue;
                    }
                    let ident = field.ident.as_ref().expect("named field");
                    if attr.id {
                        muts.push(quote!(v.visit_id(&mut self.#ident);));
                    } else {
                        imm.push(quote!(VisitTimelines::visit_timelines(&self.#ident, v);));
                        muts.push(
                            quote!(VisitTimelines::visit_timelines_mut(&mut self.#ident, v);),
                        );
                    }
                }
                (quote!(#(#imm)*), quote!(#(#muts)*))
            }
            Fields::Unnamed(fields) => {
                let mut imm = Vec::new();
                let mut muts = Vec::new();
                for (i, field) in fields.unnamed.iter().enumerate() {
                    let attr = match parse_field_attr(&field.attrs) {
                        Ok(a) => a,
                        Err(e) => return e.to_compile_error().into(),
                    };
                    if attr.skip {
                        continue;
                    }
                    let idx = syn::Index::from(i);
                    if attr.id {
                        muts.push(quote!(v.visit_id(&mut self.#idx);));
                    } else {
                        imm.push(quote!(VisitTimelines::visit_timelines(&self.#idx, v);));
                        muts.push(quote!(VisitTimelines::visit_timelines_mut(&mut self.#idx, v);));
                    }
                }
                (quote!(#(#imm)*), quote!(#(#muts)*))
            }
            Fields::Unit => (quote!(), quote!()),
        },
        Data::Enum(data) => {
            let mut imm_arms = Vec::new();
            let mut mut_arms = Vec::new();
            for variant in &data.variants {
                let vattr = match parse_field_attr(&variant.attrs) {
                    Ok(a) => a,
                    Err(e) => return e.to_compile_error().into(),
                };
                let vident = &variant.ident;
                if vattr.skip {
                    imm_arms.push(quote!(Self::#vident { .. } => {}));
                    mut_arms.push(quote!(Self::#vident { .. } => {}));
                    continue;
                }
                match &variant.fields {
                    Fields::Unit => {
                        imm_arms.push(quote!(Self::#vident => {}));
                        mut_arms.push(quote!(Self::#vident => {}));
                    }
                    Fields::Unnamed(fields) => {
                        let mut pats = Vec::new();
                        let mut imm = Vec::new();
                        let mut muts = Vec::new();
                        for (i, field) in fields.unnamed.iter().enumerate() {
                            let attr = match parse_field_attr(&field.attrs) {
                                Ok(a) => a,
                                Err(e) => return e.to_compile_error().into(),
                            };
                            let bind = format_ident!("f{i}");
                            if attr.skip {
                                pats.push(quote!(_));
                            } else if attr.id {
                                pats.push(quote!(#bind));
                                muts.push(quote!(v.visit_id(#bind);));
                            } else {
                                pats.push(quote!(#bind));
                                imm.push(quote!(VisitTimelines::visit_timelines(#bind, v);));
                                muts.push(quote!(VisitTimelines::visit_timelines_mut(#bind, v);));
                            }
                        }
                        imm_arms.push(quote!(Self::#vident(#(#pats),*) => { #(#imm)* }));
                        mut_arms.push(quote!(Self::#vident(#(#pats),*) => { #(#muts)* }));
                    }
                    Fields::Named(fields) => {
                        let mut pats = Vec::new();
                        let mut imm = Vec::new();
                        let mut muts = Vec::new();
                        for field in &fields.named {
                            let attr = match parse_field_attr(&field.attrs) {
                                Ok(a) => a,
                                Err(e) => return e.to_compile_error().into(),
                            };
                            let ident = field.ident.as_ref().expect("named field");
                            if attr.skip {
                                pats.push(quote!(#ident: _));
                            } else if attr.id {
                                pats.push(quote!(#ident));
                                muts.push(quote!(v.visit_id(#ident);));
                            } else {
                                pats.push(quote!(#ident));
                                imm.push(quote!(VisitTimelines::visit_timelines(#ident, v);));
                                muts.push(quote!(VisitTimelines::visit_timelines_mut(#ident, v);));
                            }
                        }
                        imm_arms.push(quote!(Self::#vident { #(#pats),* } => { #(#imm)* }));
                        mut_arms.push(quote!(Self::#vident { #(#pats),* } => { #(#muts)* }));
                    }
                }
            }
            (
                quote!(match self { #(#imm_arms)* }),
                quote!(match self { #(#mut_arms)* }),
            )
        }
        Data::Union(u) => {
            return syn::Error::new(u.union_token.span, "VisitTimelines does not support unions")
                .to_compile_error()
                .into();
        }
    };

    quote! {
        impl #impl_generics VisitTimelines for #name #ty_generics #where_clause {
            fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
                #visit_body
            }
            fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
                #visit_mut_body
            }
        }
    }
    .into()
}
