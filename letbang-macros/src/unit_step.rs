//! Checks that `do!` steps and plain statements have no value to lose.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote, quote_spanned, ToTokens};
use syn::spanned::Spanned;
use syn::Expr;

use crate::crate_path::letbang_path;

/// A statement that only compiles if `value`, produced by `step`, is `()`.
pub(crate) fn require_unit(step: &Expr, value: &impl ToTokens) -> TokenStream2 {
    let crate_path = letbang_path();
    let span = Span::mixed_site().located_at(step.span());
    quote_spanned! {span=> #crate_path::__private::require_unit(#value); }
}

/// An ordinary expression statement, which must also produce `()`.
///
/// Macros are left alone, since some, like `panic!`, never produce anything.
pub(crate) fn lower_plain(expression: &Expr) -> TokenStream2 {
    if matches!(expression, Expr::Macro(_)) {
        return quote! { #expression; };
    }
    let crate_path = letbang_path();
    let span = Span::mixed_site().located_at(expression.span());
    quote_spanned! {span=>
        #[allow(unused_braces)]
        #crate_path::__private::require_no_value(#expression);
    }
}
