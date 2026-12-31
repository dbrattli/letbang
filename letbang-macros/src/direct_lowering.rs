//! Lowers a block to ordinary Rust statements that exit on the first failure.
//!
//! Statements stay in one scope instead of nesting in closures, so steps can
//! borrow earlier values, and temporaries are dropped after each step.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote, quote_spanned, ToTokens};
use syn::spanned::Spanned;
use syn::{Expr, Pat};

use crate::binding_group::{declare, merge_group};
use crate::crate_path::letbang_path;
use crate::syntax::{AndBinding, Binding, CeBody, Statement};

const UNSUPPORTED_AND: &str = "`and!` is not supported by `result!` or `option!`, which stop at \
the first failure; use `async_result!` to run steps concurrently, or `builder!` with \
`ValidationBuilder` to accumulate errors";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirectKind {
    Result,
    Option,
    AsyncResult,
}

impl DirectKind {
    fn success(self, value: &impl ToTokens) -> TokenStream2 {
        match self {
            Self::Result | Self::AsyncResult => quote! { ::core::result::Result::Ok(#value) },
            Self::Option => quote! { ::core::option::Option::Some(#value) },
        }
    }

    /// The step's own `Result` or `Option`.
    fn evaluate(self, computation: &impl ToTokens) -> TokenStream2 {
        match self {
            Self::Result | Self::Option => quote!(#computation),
            // Spanned so that a step which is not a future is reported there.
            Self::AsyncResult => {
                let span = Span::mixed_site().located_at(computation.span());
                quote_spanned! {span=> (#computation).await }
            }
        }
    }

    /// The step's value, or an exit from the block if it failed.
    fn unwrap(self, computation: &impl ToTokens) -> TokenStream2 {
        let outcome = self.evaluate(computation);
        // Located at the step, so that type errors are reported there.
        let span = Span::mixed_site().located_at(computation.span());
        let value = format_ident!("__ce_value", span = span);
        let error = format_ident!("__ce_error", span = span);

        match self {
            Self::Result | Self::AsyncResult => quote_spanned! {span=>
                match #outcome {
                    ::core::result::Result::Ok(#value) => #value,
                    ::core::result::Result::Err(#error) => {
                        return ::core::result::Result::Err(#error)
                    }
                }
            },
            Self::Option => quote_spanned! {span=>
                match #outcome {
                    ::core::option::Option::Some(#value) => #value,
                    ::core::option::Option::None => return ::core::option::Option::None,
                }
            },
        }
    }

    /// Runs `body` in a scope of its own, which its exits do not leave.
    fn scope(self, body: TokenStream2) -> TokenStream2 {
        match self {
            Self::Result => quote! { (|| -> ::core::result::Result<_, _> { #body })() },
            Self::Option => quote! { (|| -> ::core::option::Option<_> { #body })() },
            Self::AsyncResult => quote! { async { #body }.await },
        }
    }
}

fn lower_bind(binding: &Binding, and_bindings: &[AndBinding], kind: DirectKind) -> TokenStream2 {
    let Some(first) = and_bindings.first() else {
        return declare(binding, &kind.unwrap(&binding.expression));
    };
    if kind != DirectKind::AsyncResult {
        return syn::Error::new(first.keyword.span(), UNSUPPORTED_AND).to_compile_error();
    }

    let crate_path = letbang_path();
    let value = format_ident!("__ce_merged", span = Span::mixed_site());
    let group = merge_group(binding, and_bindings, &value, &|span, left, right| {
        quote_spanned! {span=> #crate_path::__private::merge(#left, #right) }
    });
    let merged = kind.unwrap(&group.computation);
    let declarations = group.declarations;
    quote! {
        let #value = #merged;
        #declarations
    }
}

fn lower_try_with(
    body: &[Statement],
    pattern: &Pat,
    handler: &[Statement],
    kind: DirectKind,
) -> TokenStream2 {
    let protected = kind.scope(lower_statements(body, kind));
    let handler = kind.scope(lower_statements(handler, kind));
    let outcome = format_ident!("__ce_outcome", span = Span::mixed_site());
    let error = format_ident!("__ce_error", span = Span::mixed_site());
    let success = kind.success(&quote!(_));
    let (failure, reason) = match kind {
        DirectKind::Result | DirectKind::AsyncResult => (
            quote! { ::core::result::Result::Err(#error) },
            quote!(#error),
        ),
        DirectKind::Option => (quote! { ::core::option::Option::None }, quote!(())),
    };

    quote! {
        match #protected {
            // Returned as is, so that both parts have the same type.
            #outcome @ #success => #outcome,
            #failure => {
                let #pattern = #reason;
                #handler
            }
        }
    }
}

fn lower_statement(statement: &Statement, kind: DirectKind) -> TokenStream2 {
    match statement {
        Statement::Let(binding) => declare(binding, &binding.expression.to_token_stream()),
        Statement::Bind {
            binding,
            and_bindings,
        } => lower_bind(binding, and_bindings, kind),
        Statement::Do { computation } => {
            let value = kind.unwrap(computation);
            quote! { let _ = #value; }
        }
        Statement::While { condition, body } => {
            let body = lower_statements(body, kind);
            quote! { while #condition { #body } }
        }
        Statement::For {
            pattern,
            iterable,
            body,
        } => lower_for(pattern, iterable, body, kind),
        Statement::TryWith {
            body,
            pattern,
            handler,
        } => lower_try_with(body, pattern, handler, kind),
        Statement::Return { value } => {
            let success = kind.success(value);
            quote! { return #success; }
        }
        Statement::ReturnComputation { computation } => {
            let outcome = kind.evaluate(computation);
            quote! { return #outcome; }
        }
    }
}

fn lower_for(pattern: &Pat, iterable: &Expr, body: &[Statement], kind: DirectKind) -> TokenStream2 {
    let body = lower_statements(body, kind);
    quote! { for #pattern in #iterable { #body } }
}

fn lower_statements(statements: &[Statement], kind: DirectKind) -> TokenStream2 {
    statements
        .iter()
        .map(|statement| lower_statement(statement, kind))
        .collect()
}

pub(crate) fn expand_direct(body: CeBody, kind: DirectKind) -> TokenStream2 {
    let body = lower_statements(&body.statements, kind);

    match kind {
        DirectKind::Result | DirectKind::Option => kind.scope(body),
        // `move`, so that the future can outlive the function creating it.
        DirectKind::AsyncResult => quote! { async move { #body } },
    }
}
