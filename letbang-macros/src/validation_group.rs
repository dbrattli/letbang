//! Lowers the groups of `validation!` and `async_validation!`, which collect errors.

use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::{format_ident, quote, quote_spanned, ToTokens};

use crate::binding_group::{declare, group_bindings};
use crate::crate_path::letbang_path;
use crate::direct_lowering::located_at;
use crate::syntax::{AndBinding, Binding};

/// Runs every step in turn, and collects the errors.
pub(crate) fn collect_in_order(binding: &Binding, and_bindings: &[AndBinding]) -> TokenStream2 {
    let bindings: Vec<_> = group_bindings(binding, and_bindings).collect();
    let steps: Vec<_> = bindings.iter().map(|binding| &binding.expression).collect();
    collect_outcomes(&bindings, &steps)
}

/// Awaits every step concurrently, also after a failure, and then collects the errors.
///
/// Joins nest to the right, and so does the pattern that takes the outcomes apart.
pub(crate) fn collect_concurrently(binding: &Binding, and_bindings: &[AndBinding]) -> TokenStream2 {
    let crate_path = letbang_path();
    let bindings: Vec<_> = group_bindings(binding, and_bindings).collect();
    let outcomes = numbered("outcome", bindings.len());

    let mut pattern = TokenStream2::new();
    let mut joined = TokenStream2::new();
    for (index, (binding, outcome)) in bindings.iter().zip(&outcomes).enumerate().rev() {
        let step = &binding.expression;
        (pattern, joined) = match and_bindings.get(index) {
            None => (quote!(#outcome), quote!(#step)),
            Some(next) => {
                let span = Span::mixed_site().located_at(next.keyword.span());
                let join = quote_spanned! {span=>
                    #crate_path::__private::join_futures(#step, #joined)
                };
                (quote!((#outcome, #pattern)), join)
            }
        };
    }
    let collected = collect_outcomes(&bindings, &outcomes);

    quote! {
        let #pattern = #joined.await;
        #collected
    }
}

/// Collects the errors of every outcome in one list, or binds the values.
///
/// A statement for each outcome drops its temporaries before the next one is
/// evaluated.
fn collect_outcomes(bindings: &[&Binding], outcomes: &[impl ToTokens]) -> TokenStream2 {
    let crate_path = letbang_path();
    let errors = format_ident!("__ce_errors", span = Span::mixed_site());
    let values = numbered("value", bindings.len());
    let steps = bindings.iter().zip(&values).zip(outcomes);
    let steps = steps.map(|((binding, value), outcome)| {
        let span = located_at(&binding.expression);
        quote_spanned! {span=>
            let #value = #crate_path::__private::collect_errors(&mut #errors, #outcome);
        }
    });
    let declarations = bindings.iter().zip(&values);
    let declarations = declarations.map(|(binding, value)| declare(binding, &quote!(#value)));

    quote! {
        let mut #errors = ::std::vec::Vec::new();
        #(#steps)*
        let (#(#values,)*) = match (#(#values,)*) {
            (#(::core::option::Option::Some(#values),)*) => (#(#values,)*),
            _ => return ::core::result::Result::Err(#errors),
        };
        #(#declarations)*
    }
}

/// Generated variables, one for each step of a group.
fn numbered(name: &str, count: usize) -> Vec<Ident> {
    (0..count)
        .map(|index| format_ident!("__ce_{}_{}", name, index, span = Span::mixed_site()))
        .collect()
}
