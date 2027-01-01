//! Lowers a block to ordinary Rust statements that exit on the first failure.
//!
//! Statements stay in one scope instead of nesting in closures, so steps can
//! borrow earlier values, and temporaries are dropped after each step.

use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::{format_ident, quote, quote_spanned, ToTokens};
use syn::spanned::Spanned;
use syn::{Expr, Pat, Type};

use crate::binding_group::{declare, group_bindings, merge_group, BindingGroup};
use crate::choice::{choose_arm, choose_branch};
use crate::crate_path::letbang_path;
use crate::syntax::{AndBinding, Arm, Binding, Branch, CeBody, Scrutinee, Statement};
use crate::unit_step::{lower_plain, require_unit};
use crate::validation_group::{collect_concurrently, collect_in_order};

const UNSUPPORTED_AND: &str = "`and!` is not supported by `result!` or `option!`, which stop at \
the first failure; use `validation!` to accumulate errors, or `async_result!` to run steps \
concurrently";

const UNSUPPORTED_YIELD: &str =
    "`yield` is only supported by `seq!`, and by `builder!` with a builder for sequences";

/// The kind of a block. Those with a return type convert the errors of their steps.
#[derive(Clone, Copy)]
pub(crate) enum DirectKind<'a> {
    Result(Option<&'a Type>),
    Option,
    AsyncResult(Option<&'a Type>),
    Validation,
    AsyncValidation,
}

impl DirectKind<'_> {
    fn success(self, value: &impl ToTokens) -> TokenStream2 {
        match self {
            Self::Option => quote! { ::core::option::Option::Some(#value) },
            Self::Result(_) | Self::AsyncResult(_) | Self::Validation | Self::AsyncValidation => {
                quote! { ::core::result::Result::Ok(#value) }
            }
        }
    }

    /// Whether the errors of steps are converted to the block's own error type.
    fn converts_errors(self) -> bool {
        matches!(self, Self::Result(Some(_)) | Self::AsyncResult(Some(_)))
    }

    /// Leaves the block with `outcome`.
    ///
    /// An `async` block cannot declare its return type, so each exit states it.
    fn exit(self, outcome: &TokenStream2, span: Span) -> TokenStream2 {
        match self {
            Self::AsyncResult(Some(returns)) => quote_spanned! {span=>
                return ::core::convert::identity::<#returns>(#outcome)
            },
            _ => quote_spanned! {span=> return #outcome },
        }
    }

    /// Leaves the block with the outcome of a step, as `return!` does.
    fn exit_with_step(self, step: &Expr) -> TokenStream2 {
        let span = located_at(step);
        let outcome = self.evaluate(step);
        if !self.converts_errors() {
            return self.exit(&outcome, span);
        }
        let converted = quote_spanned! {span=>
            ::core::result::Result::map_err(#outcome, ::core::convert::From::from)
        };
        self.exit(&converted, span)
    }

    /// Turns a step into the `Result` or `Option` that this kind of block uses.
    fn evaluate(self, step: &impl ToTokens) -> TokenStream2 {
        let span = located_at(step);
        match self {
            Self::Result(_) | Self::Option => quote!(#step),
            Self::AsyncResult(_) => quote_spanned! {span=> (#step).await },
            Self::Validation => {
                let crate_path = letbang_path();
                quote_spanned! {span=> #crate_path::__private::into_validation(#step) }
            }
            Self::AsyncValidation => {
                let crate_path = letbang_path();
                quote_spanned! {span=> #crate_path::__private::into_validation((#step).await) }
            }
        }
    }

    /// The value of an evaluated step, or an exit from the block if it failed.
    fn unwrap(self, outcome: &TokenStream2, span: Span) -> TokenStream2 {
        let error = format_ident!("__ce_error", span = span);
        let reason = if self.converts_errors() {
            quote_spanned! {span=> ::core::convert::From::from(#error) }
        } else {
            quote!(#error)
        };
        self.unwrap_or_exit(outcome, &error, &reason, span)
    }

    /// Like `unwrap`, where `reason` is what the block makes of the step's `error`.
    fn unwrap_or_exit(
        self,
        outcome: &TokenStream2,
        error: &Ident,
        reason: &TokenStream2,
        span: Span,
    ) -> TokenStream2 {
        let value = format_ident!("__ce_value", span = span);

        match self {
            Self::Option => quote_spanned! {span=>
                match #outcome {
                    ::core::option::Option::Some(#value) => #value,
                    ::core::option::Option::None => return ::core::option::Option::None,
                }
            },
            Self::Result(_) | Self::AsyncResult(_) | Self::Validation | Self::AsyncValidation => {
                let failure = quote_spanned! {span=> ::core::result::Result::Err(#reason) };
                let exit = self.exit(&failure, span);
                quote_spanned! {span=>
                    match #outcome {
                        ::core::result::Result::Ok(#value) => #value,
                        ::core::result::Result::Err(#error) => #exit,
                    }
                }
            }
        }
    }

    fn run_step(self, step: &impl ToTokens) -> TokenStream2 {
        self.unwrap(&self.evaluate(step), located_at(step))
    }

    /// Runs `body` in a scope of its own, which its exits do not leave.
    fn scope(self, body: TokenStream2) -> TokenStream2 {
        match self {
            Self::Result(Some(returns)) => quote! { (|| -> #returns { #body })() },
            Self::Result(None) => quote! { (|| -> ::core::result::Result<_, _> { #body })() },
            Self::Option => quote! { (|| -> ::core::option::Option<_> { #body })() },
            Self::AsyncResult(_) | Self::AsyncValidation => quote! { async { #body }.await },
            Self::Validation => quote! {
                (|| -> ::core::result::Result<_, ::std::vec::Vec<_>> { #body })()
            },
        }
    }
}

/// The span of generated code that reports its errors at `step`.
pub(crate) fn located_at(step: &impl ToTokens) -> Span {
    Span::mixed_site().located_at(step.span())
}

fn lower_bind(binding: &Binding, and_bindings: &[AndBinding], kind: DirectKind) -> TokenStream2 {
    let Some(first) = and_bindings.first() else {
        return declare(binding, &kind.run_step(&binding.expression));
    };
    match kind {
        DirectKind::Result(_) | DirectKind::Option => {
            let error = syn::Error::new(first.keyword.span(), UNSUPPORTED_AND).to_compile_error();
            // Still declares the names, so that later uses are not reported too.
            let declarations = group_bindings(binding, and_bindings)
                .map(|binding| declare(binding, &kind.run_step(&binding.expression)));
            quote! { #error #(#declarations)* }
        }
        DirectKind::AsyncResult(_) => lower_concurrent_group(binding, and_bindings, kind),
        DirectKind::Validation => collect_in_order(binding, and_bindings),
        DirectKind::AsyncValidation => collect_concurrently(binding, and_bindings),
    }
}

/// Joins the steps of a group, after converting their errors if the block does.
fn lower_concurrent_group(
    binding: &Binding,
    and_bindings: &[AndBinding],
    kind: DirectKind,
) -> TokenStream2 {
    let crate_path = letbang_path();
    let value = format_ident!("__ce_merged", span = Span::mixed_site());
    let prepare = |step: &Expr| {
        if !kind.converts_errors() {
            return quote!(#step);
        }
        let span = located_at(step);
        quote_spanned! {span=> #crate_path::__private::convert_error(#step) }
    };
    let merge = |span, left, right| {
        quote_spanned! {span=> #crate_path::__private::merge_futures(#left, #right) }
    };
    let BindingGroup {
        computation,
        declarations,
    } = merge_group(binding, and_bindings, &value, &prepare, &merge);
    let span = located_at(&computation);
    let error = format_ident!("__ce_error", span = span);
    // The steps already have the block's error type.
    let merged = kind.unwrap_or_exit(&kind.evaluate(&computation), &error, &quote!(#error), span);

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
        DirectKind::Option => (quote! { ::core::option::Option::None }, quote!(())),
        DirectKind::Result(_)
        | DirectKind::AsyncResult(_)
        | DirectKind::Validation
        | DirectKind::AsyncValidation => (
            quote! { ::core::result::Result::Err(#error) },
            quote!(#error),
        ),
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
            let exit = kind.exit(&kind.success(value), Span::mixed_site());
            quote! { #exit; }
        }
        Statement::ReturnComputation { computation, .. } => {
            let exit = kind.exit_with_step(computation);
            quote! { #exit; }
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
        DirectKind::Result(_) | DirectKind::Option | DirectKind::Validation => kind.scope(body),
        // `move`, so that the future can outlive the function creating it.
        DirectKind::AsyncResult(_) | DirectKind::AsyncValidation => quote! { async move { #body } },
    }
}
