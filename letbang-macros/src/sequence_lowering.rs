//! Lowers a `seq!` block to an `async` block that pauses at each `yield`.
//!
//! Like direct lowering, it keeps the statements in one scope, so that they can
//! borrow earlier values.

use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::{format_ident, quote, ToTokens};
use syn::spanned::Spanned;

use crate::binding_group::declare;
use crate::choice::{choose_arm, choose_branch};
use crate::crate_path::letbang_path;
use crate::syntax::{Scrutinee, Statement};
use crate::unit_step::lower_plain;

const UNSUPPORTED_STEP: &str = "`seq!` has no steps to run, only items to `yield`; use `let` for \
an ordinary value, or `for!` to go through another sequence";

const UNSUPPORTED_END: &str =
    "`seq!` produces items with `yield`, and has no `return`, `return!`, or `try!`";

fn unsupported(at: &impl ToTokens, message: &str) -> TokenStream2 {
    syn::Error::new(at.span(), message).to_compile_error()
}

fn lower_statement(statement: &Statement, slot: &Ident) -> TokenStream2 {
    let lower = |statements: &[Statement]| lower_statements(statements, slot);
    let item = format_ident!("__ce_item", span = Span::mixed_site());

    match statement {
        Statement::Let(binding) => declare(binding, &binding.expression.to_token_stream()),
        Statement::Plain { expression } => lower_plain(expression),
        // A statement of its own drops the temporaries of `value` before the pause.
        Statement::Yield { value, .. } => quote! {
            let #item = #value;
            #slot.put(#item).await;
        },
        Statement::YieldFrom { sequence, .. } => quote! {
            for #item in #sequence { #slot.put(#item).await; }
        },
        Statement::While { condition, body } => {
            let body = lower(body);
            quote! { while #condition { #body } }
        }
        Statement::For {
            pattern,
            iterable,
            body,
        } => {
            let body = lower(body);
            quote! { for #pattern in #iterable { #body } }
        }
        Statement::If {
            branches,
            otherwise,
            ..
        } => {
            let bodies = branches.iter().map(|branch| lower(&branch.body)).collect();
            choose_branch(
                branches,
                bodies,
                lower(otherwise.as_deref().unwrap_or_default()),
            )
        }
        Statement::Match {
            scrutinee: Scrutinee::Value(value),
            arms,
            ..
        } => choose_arm(
            value,
            arms,
            arms.iter().map(|arm| lower(&arm.body)).collect(),
        ),
        Statement::Match {
            scrutinee: Scrutinee::Step(step),
            ..
        } => unsupported(step, UNSUPPORTED_STEP),
        Statement::Bind { binding, .. } => unsupported(&binding.expression, UNSUPPORTED_STEP),
        Statement::Do { computation } => unsupported(computation, UNSUPPORTED_STEP),
        Statement::Return { value } => unsupported(value, UNSUPPORTED_END),
        Statement::ReturnComputation { keyword, .. } => unsupported(keyword, UNSUPPORTED_END),
        Statement::TryWith { pattern, .. } => unsupported(pattern, UNSUPPORTED_END),
    }
}

fn lower_statements(statements: &[Statement], slot: &Ident) -> TokenStream2 {
    statements
        .iter()
        .map(|statement| lower_statement(statement, slot))
        .collect()
}

pub(crate) fn expand_sequence(statements: &[Statement]) -> TokenStream2 {
    let crate_path = letbang_path();
    let slot = format_ident!("__ce_slot", span = Span::mixed_site());
    let body = lower_statements(statements, &slot);
    // `move`, so that the sequence can outlive the function creating it.
    quote! {
        #crate_path::__private::sequence(move |#slot| async move { #body })
    }
}
