//! How the statements of a block end, and what they produce.

use std::slice::from_ref;

use proc_macro2::Span;
use syn::spanned::Spanned;

use crate::syntax::{Branch, Statement};

/// Whether the statements always end the block, with `return` or `try!`.
///
/// Code after them would never run.
pub(crate) fn always_returns(statements: &[Statement]) -> bool {
    statements.last().is_some_and(|statement| match statement {
        Statement::Return { .. } | Statement::ReturnComputation { .. } => true,
        Statement::TryWith { body, handler, .. } => always_returns(body) && always_returns(handler),
        Statement::If {
            branches,
            otherwise: Some(otherwise),
            ..
        } => bodies(branches).all(always_returns) && always_returns(otherwise),
        Statement::Match { arms, .. } => arms.iter().all(|arm| always_returns(&arm.body)),
        _ => false,
    })
}

/// The location of the last statement, if it leaves no value that the user may have
/// meant to return.
///
/// An `if` or `match` with a `return` in some branches is more likely to lack one in
/// the others.
pub(crate) fn end_without_value(statements: &[Statement]) -> Option<Span> {
    let last = statements.last()?;
    match last {
        Statement::Do { computation } => Some(computation.span()),
        Statement::Plain { expression } => Some(expression.span()),
        Statement::While { condition, .. } => Some(condition.span()),
        Statement::For { iterable, .. } => Some(iterable.span()),
        Statement::If { keyword, .. } if !may_return(from_ref(last)) => Some(keyword.span),
        Statement::Match { keyword, .. } if !may_return(from_ref(last)) => Some(keyword.span),
        _ => None,
    }
}

/// Whether the statements contain a `return` that ends the block.
pub(crate) fn may_return(statements: &[Statement]) -> bool {
    any_statement(statements, &|statement| {
        matches!(
            statement,
            Statement::Return { .. } | Statement::ReturnComputation { .. }
        )
    })
}

/// Whether the statements produce a sequence, which needs no final `return`.
pub(crate) fn contains_yield(statements: &[Statement]) -> bool {
    any_statement(statements, &|statement| {
        matches!(
            statement,
            Statement::Yield { .. } | Statement::YieldFrom { .. }
        )
    })
}

fn bodies(branches: &[Branch]) -> impl Iterator<Item = &[Statement]> {
    branches.iter().map(|branch| branch.body.as_slice())
}

/// Searches the statements, and those nested in them.
fn any_statement(statements: &[Statement], matches: &dyn Fn(&Statement) -> bool) -> bool {
    statements.iter().any(|statement| {
        matches(statement)
            || nested_blocks(statement)
                .into_iter()
                .any(|block| any_statement(block, matches))
    })
}

fn nested_blocks(statement: &Statement) -> Vec<&[Statement]> {
    match statement {
        Statement::While { body, .. } | Statement::For { body, .. } => vec![body],
        Statement::TryWith { body, handler, .. } => vec![body, handler],
        Statement::If {
            branches,
            otherwise,
            ..
        } => bodies(branches).chain(otherwise.as_deref()).collect(),
        Statement::Match { arms, .. } => arms.iter().map(|arm| arm.body.as_slice()).collect(),
        Statement::Let(_)
        | Statement::Bind { .. }
        | Statement::Do { .. }
        | Statement::Plain { .. }
        | Statement::Yield { .. }
        | Statement::YieldFrom { .. }
        | Statement::Return { .. }
        | Statement::ReturnComputation { .. } => Vec::new(),
    }
}
