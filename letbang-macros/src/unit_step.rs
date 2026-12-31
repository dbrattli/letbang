//! The check that a `do!` step has no value to lose.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote_spanned, ToTokens};
use syn::spanned::Spanned;
use syn::Expr;

use crate::crate_path::letbang_path;

/// A statement that only compiles if `value`, produced by `step`, is `()`.
pub(crate) fn require_unit(step: &Expr, value: &impl ToTokens) -> TokenStream2 {
    let crate_path = letbang_path();
    let span = Span::mixed_site().located_at(step.span());
    quote_spanned! {span=> #crate_path::__private::require_unit(#value); }
}
