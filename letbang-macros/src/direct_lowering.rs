//! Lowers a block to ordinary Rust statements that exit on the first failure.
//!
//! Statements stay in one scope instead of nesting in closures, so steps can
//! borrow earlier values, and temporaries are dropped after each step.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote, quote_spanned, ToTokens};
use syn::spanned::Spanned;
use syn::{Expr, Pat};

use crate::binding_group::{declare, merge_group, BindingGroup};
use crate::choice::{choose_arm, choose_branch};
use crate::crate_path::letbang_path;
use crate::syntax::{AndBinding, Arm, Binding, Branch, CeBody, Scrutinee, Statement};
use crate::unit_step::{lower_plain, require_unit};

const UNSUPPORTED_AND: &str = "`and!` is not supported by `result!` or `option!`, which stop at \
the first failure; use `validation!` to accumulate errors, or `async_result!` to run steps \
concurrently";

const UNSUPPORTED_YIELD: &str =
    "`yield` is only supported by `builder!`, with a builder for sequences";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirectKind {
    Result,
    Option,
    AsyncResult,
    Validation,
}

impl DirectKind {
    fn success(self, value: &impl ToTokens) -> TokenStream2 {
        match self {
            Self::Option => quote! { ::core::option::Option::Some(#value) },
            Self::Result | Self::AsyncResult | Self::Validation => {
                quote! { ::core::result::Result::Ok(#value) }
            }
        }
    }

    /// Turns a step into the `Result` or `Option` that this kind of block uses.
    fn evaluate(self, step: &impl ToTokens) -> TokenStream2 {
        let span = located_at(step);
        match self {
            Self::Result | Self::Option => quote!(#step),
            Self::AsyncResult => quote_spanned! {span=> (#step).await },
            Self::Validation => {
                let crate_path = letbang_path();
                quote_spanned! {span=> #crate_path::__private::into_validation(#step) }
            }
        }
    }

    /// The value of an evaluated step, or an exit from the block if it failed.
    fn unwrap(self, outcome: &TokenStream2, span: Span) -> TokenStream2 {
        let value = format_ident!("__ce_value", span = span);
        let error = format_ident!("__ce_error", span = span);

        match self {
            Self::Option => quote_spanned! {span=>
                match #outcome {
                    ::core::option::Option::Some(#value) => #value,
                    ::core::option::Option::None => return ::core::option::Option::None,
                }
            },
            Self::Result | Self::AsyncResult | Self::Validation => quote_spanned! {span=>
                match #outcome {
                    ::core::result::Result::Ok(#value) => #value,
                    ::core::result::Result::Err(#error) => {
                        return ::core::result::Result::Err(#error)
                    }
                }
            },
        }
    }

    fn run_step(self, step: &impl ToTokens) -> TokenStream2 {
        self.unwrap(&self.evaluate(step), located_at(step))
    }

    /// Runs `body` in a scope of its own, which its exits do not leave.
    fn scope(self, body: TokenStream2) -> TokenStream2 {
        match self {
            Self::Result => quote! { (|| -> ::core::result::Result<_, _> { #body })() },
            Self::Option => quote! { (|| -> ::core::option::Option<_> { #body })() },
            Self::AsyncResult => quote! { async { #body }.await },
            Self::Validation => quote! {
                (|| -> ::core::result::Result<_, ::std::vec::Vec<_>> { #body })()
            },
        }
    }
}

/// The span of generated code that reports its errors at `step`.
fn located_at(step: &impl ToTokens) -> Span {
    Span::mixed_site().located_at(step.span())
}

fn lower_bind(binding: &Binding, and_bindings: &[AndBinding], kind: DirectKind) -> TokenStream2 {
    let Some(first) = and_bindings.first() else {
        return declare(binding, &kind.run_step(&binding.expression));
    };
    match kind {
        DirectKind::Result | DirectKind::Option => {
            let error = syn::Error::new(first.keyword.span(), UNSUPPORTED_AND).to_compile_error();
            // Still declares the names, so that later uses are not reported too.
            let declarations = std::iter::once(binding)
                .chain(and_bindings.iter().map(|and_binding| &and_binding.binding))
                .map(|binding| declare(binding, &kind.run_step(&binding.expression)));
            quote! { #error #(#declarations)* }
        }
        DirectKind::AsyncResult => lower_concurrent_group(binding, and_bindings),
        DirectKind::Validation => lower_validation_group(binding, and_bindings),
    }
}

fn lower_concurrent_group(binding: &Binding, and_bindings: &[AndBinding]) -> TokenStream2 {
    let crate_path = letbang_path();
    let value = format_ident!("__ce_merged", span = Span::mixed_site());
    let BindingGroup {
        computation,
        declarations,
    } = merge_group(binding, and_bindings, &value, &|span, left, right| {
        quote_spanned! {span=> #crate_path::__private::merge_futures(#left, #right) }
    });
    let merged = DirectKind::AsyncResult.run_step(&computation);

    quote! {
        let #value = #merged;
        #declarations
    }
}

/// Runs every step, collecting the errors in one list, and then binds the values.
///
/// A statement for each step drops its temporaries before the next one runs.
fn lower_validation_group(binding: &Binding, and_bindings: &[AndBinding]) -> TokenStream2 {
    let crate_path = letbang_path();
    let errors = format_ident!("__ce_errors", span = Span::mixed_site());
    let bindings: Vec<_> = std::iter::once(binding)
        .chain(and_bindings.iter().map(|and_binding| &and_binding.binding))
        .collect();
    let values: Vec<_> = (0..bindings.len())
        .map(|index| format_ident!("__ce_value_{index}", span = Span::mixed_site()))
        .collect();
    let steps = bindings.iter().zip(&values).map(|(binding, value)| {
        let step = &binding.expression;
        let span = located_at(step);
        quote_spanned! {span=>
            let #value = #crate_path::__private::collect_errors(&mut #errors, #step);
        }
    });
    let declarations = bindings
        .iter()
        .zip(&values)
        .map(|(binding, value)| declare(binding, &quote!(#value)));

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
        DirectKind::Result | DirectKind::AsyncResult | DirectKind::Validation => (
            quote! { ::core::result::Result::Err(#error) },
            quote!(#error),
        ),
        DirectKind::Option => (quote! { ::core::option::Option::None }, quote!(())),
    };

    quote! {
        return match #protected {
            // Returned as is, so that both parts have the same type.
            #outcome @ #success => #outcome,
            #failure => {
                let #pattern = #reason;
                #handler
            }
        };
    }
}

fn lower_if(
    branches: &[Branch],
    otherwise: Option<&[Statement]>,
    kind: DirectKind,
) -> TokenStream2 {
    let bodies = branches
        .iter()
        .map(|branch| lower_statements(&branch.body, kind))
        .collect();
    let otherwise = lower_statements(otherwise.unwrap_or_default(), kind);
    choose_branch(branches, bodies, otherwise)
}

fn lower_match(scrutinee: &Scrutinee, arms: &[Arm], kind: DirectKind) -> TokenStream2 {
    let bodies = arms
        .iter()
        .map(|arm| lower_statements(&arm.body, kind))
        .collect();
    match scrutinee {
        Scrutinee::Value(value) => choose_arm(value, arms, bodies),
        Scrutinee::Step(step) => {
            // A statement of its own drops the step's temporaries before the arms run.
            let matched = format_ident!("__ce_matched", span = located_at(step));
            let value = kind.run_step(step);
            let chosen = choose_arm(&matched, arms, bodies);
            quote! {{ let #matched = #value; #chosen }}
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
        Statement::Do { computation } => require_unit(computation, &kind.run_step(computation)),
        Statement::Plain { expression } => lower_plain(expression),
        Statement::While { condition, body } => {
            let body = lower_statements(body, kind);
            quote! { while #condition { #body } }
        }
        Statement::For {
            pattern,
            iterable,
            body,
        } => lower_for(pattern, iterable, body, kind),
        Statement::If {
            branches,
            otherwise,
            ..
        } => lower_if(branches, otherwise.as_deref(), kind),
        Statement::Match {
            scrutinee, arms, ..
        } => lower_match(scrutinee, arms, kind),
        Statement::TryWith {
            body,
            pattern,
            handler,
        } => lower_try_with(body, pattern, handler, kind),
        Statement::Yield { keyword, .. } | Statement::YieldFrom { keyword, .. } => {
            syn::Error::new(keyword.span, UNSUPPORTED_YIELD).to_compile_error()
        }
        Statement::Return { value } => {
            let success = kind.success(value);
            quote! { return #success; }
        }
        Statement::ReturnComputation { computation, .. } => {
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
        DirectKind::Result | DirectKind::Option | DirectKind::Validation => kind.scope(body),
        // `move`, so that the future can outlive the function creating it.
        DirectKind::AsyncResult => quote! { async move { #body } },
    }
}
