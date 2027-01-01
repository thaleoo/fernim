//! The `#[scene]` attribute and the `#[derive(Visual)]` of [`fernim`](https://docs.rs/fernim).
//!
//! Use them through `fernim::scene` and `fernim::Visual`; this crate does not work on its own,
//! because the expansions refer to `::fernim`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Fields, FnArg, Index, ItemFn, Member, Path, ReturnType};

const EXPECTED: &str = "#[scene] expects fn name(sc: &mut Scene)";

/// Registers a function as a scene that `fernim::run()` can render.
///
/// For free functions only; on an associated function inside an `impl` the
/// errors are confusing. See `fernim::scene` for the full documentation.
///
/// The function must have exactly this shape: no generics, not `async`,
/// not `unsafe`, no return value, and one parameter that is not `self`.
///
/// ```text
/// use fernim::prelude::*;
///
/// #[scene]
/// fn intro(sc: &mut Scene) {
///     sc.add(Circle(1.0));
///     sc.wait(1.0);
/// }
///
/// fn main() {
///     fernim::run();
/// }
/// ```
///
/// The function is left as it is. The attribute adds a call to
/// `::fernim::__register_scene!`, so the crate must be a dependency named
/// `fernim` (a renamed dependency breaks the expansion). With the
/// `auto-register` feature off the attribute adds nothing.
///
/// Anything else is a compile error that points at the offending part.
#[proc_macro_attribute]
pub fn scene(attr: TokenStream, item: TokenStream) -> TokenStream {
    let attr = TokenStream2::from(attr);
    let item = TokenStream2::from(item);
    match expand(attr, item.clone()) {
        Ok(out) => out.into(),
        Err(err) => {
            // Keep the function so that the user sees one error, not one
            // more for every call to a function that "disappeared".
            let err = err.to_compile_error();
            quote!(#item #err).into()
        }
    }
}

fn expand(attr: TokenStream2, item: TokenStream2) -> syn::Result<TokenStream2> {
    if !attr.is_empty() {
        return Err(syn::Error::new_spanned(attr, EXPECTED));
    }
    let f: ItemFn = syn::parse2(item)?;
    let sig = &f.sig;
    if let Some(t) = &sig.asyncness {
        return Err(syn::Error::new(t.span(), EXPECTED));
    }
    if let Some(t) = &sig.unsafety {
        return Err(syn::Error::new(t.span(), EXPECTED));
    }
    if let Some(t) = &sig.abi {
        return Err(syn::Error::new(t.span(), EXPECTED));
    }
    if let Some(t) = &sig.constness {
        return Err(syn::Error::new(t.span(), EXPECTED));
    }
    if !sig.generics.params.is_empty() || sig.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(&sig.generics, EXPECTED));
    }
    if let Some(v) = &sig.variadic {
        return Err(syn::Error::new(v.span(), EXPECTED));
    }
    if let ReturnType::Type(_, ty) = &sig.output {
        return Err(syn::Error::new(ty.span(), EXPECTED));
    }
    match sig.inputs.len() {
        0 => return Err(syn::Error::new(sig.paren_token.span.join(), EXPECTED)),
        1 => {}
        _ => {
            let extra = sig
                .inputs
                .iter()
                .nth(1)
                .map(Spanned::span)
                .unwrap_or_else(|| sig.span());
            return Err(syn::Error::new(extra, EXPECTED));
        }
    }
    if let Some(FnArg::Receiver(r)) = sig.inputs.first() {
        return Err(syn::Error::new(r.span(), EXPECTED));
    }
    let name = &sig.ident;
    Ok(quote! {
        #f
        ::fernim::__register_scene!(#name);
    })
}

const NO_ROOT: &str = "#[derive(Visual)] needs to know what is drawn: call the field `root`, or put \
                       #[visual(root)] on it";

/// Makes a struct with a drawing inside an item: it can be added to a scene, animated, and placed
/// with `shift` and the like.
///
/// What is drawn is the field called `root`, the only one that there is, or the one with
/// `#[visual(root)]`. It is a `VItem`, or any other item that is drawn, such as a `Tex`.
///
/// ```text
/// use fernim::prelude::*;
///
/// #[derive(Clone, Visual)]
/// struct Gear {
///     root: VItem,
///     teeth: usize,
/// }
/// ```
///
/// It writes `impl Item` and `impl Visual`, which leave everything to that field. For something
/// else, write them by hand. In a crate that has `fernim-core` and not `fernim`, say it with
/// `#[visual(crate = fernim_core)]` on the struct.
#[proc_macro_derive(Visual, attributes(visual))]
pub fn visual(item: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(item as DeriveInput);
    expand_visual(&input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

fn expand_visual(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let mut core: Path = syn::parse_quote!(::fernim::core);
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("visual")) {
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("crate") {
                return Err(meta.error("expected #[visual(crate = fernim_core)]"));
            }
            core = meta.value()?.parse()?;
            Ok(())
        })?;
    }
    let Data::Struct(data) = &input.data else {
        let message = "#[derive(Visual)] is for a struct with a drawing inside";
        return Err(syn::Error::new_spanned(&input.ident, message));
    };
    let (member, ty) = root_of(&data.fields)?;

    let name = &input.ident;
    let (generics, args, bounds) = input.generics.split_for_impl();
    // what is wrong with the field is told at the field
    let item = quote_spanned!(ty.span()=> <#ty as #core::item::Item>);
    let visual = quote_spanned!(ty.span()=> <#ty as #core::item::Visual>);
    Ok(quote! {
        #[automatically_derived]
        impl #generics #core::item::Item for #name #args #bounds {
            fn render(&self, out: &mut #core::item::RenderList) {
                #item::render(&self.#member, out)
            }
            fn place_in(&mut self, frame: #core::scene::FrameRect) {
                #item::place_in(&mut self.#member, frame)
            }
        }

        #[automatically_derived]
        impl #generics #core::item::Visual for #name #args #bounds {
            fn root(&self) -> &#core::item::VItem {
                #visual::root(&self.#member)
            }
            fn root_mut(&mut self) -> &mut #core::item::VItem {
                #visual::root_mut(&mut self.#member)
            }
            fn follow(&mut self, change: &#core::coords::CoordChange) {
                #visual::follow(&mut self.#member, change)
            }
            fn cells(&self) -> ::core::option::Option<(usize, usize)> {
                #visual::cells(&self.#member)
            }
            fn turned_into_another(&mut self) {
                #visual::turned_into_another(&mut self.#member)
            }
            fn moving_picture(
                &self,
            ) -> ::core::option::Option<::std::sync::Arc<#core::item::Pixels>> {
                #visual::moving_picture(&self.#member)
            }
            fn part_changed(&mut self) {
                #visual::part_changed(&mut self.#member)
            }
        }
    })
}

/// The field that is drawn, and its type.
fn root_of(fields: &Fields) -> syn::Result<(Member, &syn::Type)> {
    let member = |i: usize, field: &syn::Field| match &field.ident {
        Some(name) => Member::Named(name.clone()),
        None => Member::Unnamed(Index::from(i)),
    };
    let mut marked = None;
    for (i, field) in fields.iter().enumerate() {
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("visual")) {
            attr.parse_nested_meta(|meta| {
                if !meta.path.is_ident("root") {
                    return Err(meta.error("expected #[visual(root)]"));
                }
                if marked.is_some() {
                    return Err(meta.error("only one field is what is drawn"));
                }
                marked = Some((member(i, field), &field.ty));
                Ok(())
            })?;
        }
    }
    let is_root = |f: &syn::Field| f.ident.as_ref().is_some_and(|name| name == "root");
    let mut all = fields.iter().enumerate();
    let found = match fields.len() {
        1 => all.next(),
        _ => all.find(|(_, f)| is_root(f)),
    };
    marked
        .or_else(|| found.map(|(i, f)| (member(i, f), &f.ty)))
        .ok_or_else(|| syn::Error::new(fields.span(), NO_ROOT))
}
