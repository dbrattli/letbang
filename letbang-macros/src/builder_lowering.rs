use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::{format_ident, quote, quote_spanned, ToTokens};
use syn::spanned::Spanned;
use syn::{Expr, Pat};

use crate::binding_group::{declare, merge_group, BindingGroup};
use crate::choice::{choose_arm, choose_branch};
use crate::crate_path::letbang_path;
use crate::flow::{always_returns, contains_yield, may_return};
use crate::syntax::{BuilderInput, Statement};

/// What the statements of a block produce between them.
#[derive(Clone, Copy)]
enum BlockKind {
    /// One value, from the final statement.
    Value,
    /// A sequence, combined from the statements that `yield`.
    Sequence,
}

const PARTIAL_RETURN: &str =
    "in `builder!`, each branch of an `if` or `match` must either always `return` or \
never do so, but one here only sometimes returns";

struct BuilderContext {
    builder: Ident,
    kind: BlockKind,
}

impl BuilderContext {
    /// The computation at the end of a loop body or sequence.
    fn end(&self) -> TokenStream2 {
        let builder = &self.builder;
        match self.kind {
            BlockKind::Value => quote! { #builder.return_(()) },
            BlockKind::Sequence => quote! { #builder.zero() },
        }
    }

    /// Runs `first`, which has no value to bind, and then the remaining statements.
    fn then(&self, first: TokenStream2, remaining: &[Statement]) -> TokenStream2 {
        let builder = &self.builder;
        match self.kind {
            BlockKind::Value => {
                let rest = lower_builder(remaining, self);
                quote! { #builder.bind(#first, move |_| #rest) }
            }
            BlockKind::Sequence if remaining.is_empty() => first,
            BlockKind::Sequence => {
                let rest = lower_builder(remaining, self);
                // Located at `first`, so that a `yield` in a builder without
                // `combine` is reported there.
                let span = Span::mixed_site().located_at(first.span());
                let combine = Ident::new("combine", span);
                quote! { #builder.#combine(#first, #builder.delay(move || #rest)) }
            }
        }
    }

    /// The builder variable, with errors about it reported at `location`.
    fn builder_at(&self, location: Span) -> Ident {
        let mut builder = self.builder.clone();
        builder.set_span(builder.span().located_at(location));
        builder
    }
}

fn lower_for(
    pattern: &Pat,
    iterable: &Expr,
    body: &[Statement],
    context: &BuilderContext,
) -> TokenStream2 {
    let builder = &context.builder;
    let item = format_ident!("__ce_item", span = Span::mixed_site());
    let body = lower_builder(body, context);

    quote! {
        #builder.for_(#iterable, move |#item| {
            let #pattern = #item;
            #body
        })
    }
}

fn lower_while(condition: &Expr, body: &[Statement], context: &BuilderContext) -> TokenStream2 {
    let builder = &context.builder;
    let body = lower_builder(body, context);
    quote! { #builder.while_(move || #condition, move || { #body }) }
}

/// The bodies of an `if` or `match`, lowered with the statements that follow it.
enum Bodies {
    /// Unit computations, or parts of a sequence, that the rest must still follow.
    Unfinished(Vec<TokenStream2>),
    /// Whole computations, which include the rest where they do not return.
    Finished(Vec<TokenStream2>),
}

fn lower_bodies(
    keyword: Span,
    bodies: &[&[Statement]],
    remaining: &[Statement],
    context: &BuilderContext,
) -> syn::Result<Bodies> {
    if bodies
        .iter()
        .any(|body| may_return(body) && !always_returns(body))
    {
        return Err(syn::Error::new(keyword, PARTIAL_RETURN));
    }
    if !bodies.iter().any(|body| always_returns(body)) {
        let lowered = bodies.iter().map(|body| lower_builder(body, context));
        return Ok(Bodies::Unfinished(lowered.collect()));
    }

    let lowered = bodies.iter().map(|body| {
        if always_returns(body) {
            lower_builder(body, context)
        } else if body.is_empty() {
            lower_builder(remaining, context)
        } else {
            context.then(lower_builder(body, context), remaining)
        }
    });
    Ok(Bodies::Finished(lowered.collect()))
}

/// Lowers an `if` or `match`, which `choose` generates, and the statements after it.
fn lower_choice(
    keyword: Span,
    bodies: &[&[Statement]],
    remaining: &[Statement],
    context: &BuilderContext,
    choose: impl FnOnce(Vec<TokenStream2>) -> TokenStream2,
) -> TokenStream2 {
    match lower_bodies(keyword, bodies, remaining, context) {
        Ok(Bodies::Unfinished(bodies)) => context.then(choose(bodies), remaining),
        Ok(Bodies::Finished(bodies)) => choose(bodies),
        Err(error) => error.to_compile_error(),
    }
}

fn lower_try_with(
    body: &[Statement],
    pattern: &Pat,
    handler: &[Statement],
    context: &BuilderContext,
) -> TokenStream2 {
    let builder = &context.builder;
    let protected = lower_builder(body, context);
    let handler = lower_builder(handler, context);
    let error = format_ident!("__ce_error", span = Span::mixed_site());

    quote! {
        #builder.try_with(#builder.delay(move || #protected),
            move |#error| {
                let #pattern = #error;
                #handler
            },
        )
    }
}

fn lower_builder(statements: &[Statement], context: &BuilderContext) -> TokenStream2 {
    let builder = &context.builder;
    let Some((statement, remaining)) = statements.split_first() else {
        return context.end();
    };

    match statement {
        Statement::Let(binding) => {
            let rest = lower_builder(remaining, context);
            let declaration = declare(binding, &binding.expression.to_token_stream());
            quote! {{ #declaration #rest }}
        }
        Statement::Bind {
            binding,
            and_bindings,
        } => {
            let value = format_ident!("__ce_value", span = Span::mixed_site());
            let BindingGroup {
                computation,
                declarations,
            } = merge_group(binding, and_bindings, &value, &|span, left, right| {
                let builder = context.builder_at(span);
                quote_spanned! {span=> #builder.merge(#left, #right) }
            });
            let rest = lower_builder(remaining, context);

            quote! {
                #builder.bind(#computation, move |#value| { #declarations #rest })
            }
        }
        Statement::Do { computation } => {
            let rest = lower_builder(remaining, context);
            quote! { #builder.bind(#computation, move |_| #rest) }
        }
        Statement::While { condition, body } => {
            context.then(lower_while(condition, body, context), remaining)
        }
        Statement::For {
            pattern,
            iterable,
            body,
        } => context.then(lower_for(pattern, iterable, body, context), remaining),
        Statement::If {
            keyword,
            branches,
            otherwise,
        } => {
            let mut bodies: Vec<_> = branches.iter().map(|branch| &branch.body[..]).collect();
            bodies.push(otherwise.as_deref().unwrap_or_default());
            lower_choice(keyword.span, &bodies, remaining, context, |mut bodies| {
                let otherwise = bodies.pop().unwrap_or_default();
                choose_branch(branches, bodies, otherwise)
            })
        }
        Statement::Match {
            keyword,
            scrutinee,
            arms,
        } => {
            let bodies: Vec<_> = arms.iter().map(|arm| &arm.body[..]).collect();
            lower_choice(keyword.span, &bodies, remaining, context, |bodies| {
                choose_arm(scrutinee, arms, bodies)
            })
        }
        Statement::TryWith {
            body,
            pattern,
            handler,
        } => lower_try_with(body, pattern, handler, context),
        Statement::Yield { keyword, value } => {
            let builder = context.builder_at(keyword.span);
            let first = quote_spanned! {keyword.span=> #builder.yield_(#value) };
            context.then(first, remaining)
        }
        Statement::YieldFrom { keyword, sequence } => {
            let builder = context.builder_at(keyword.span);
            let first = quote_spanned! {keyword.span=> #builder.yield_from(#sequence) };
            context.then(first, remaining)
        }
        Statement::Return { value } => {
            quote! { #builder.return_(#value) }
        }
        Statement::ReturnComputation { computation } => quote! { #computation },
    }
}

/// Operations are emitted as method calls, so a builder can provide them either
/// by implementing `Builder` or as inherent methods with stricter bounds.
pub(crate) fn expand_builder(input: BuilderInput) -> TokenStream2 {
    let context = BuilderContext {
        builder: format_ident!("__ce_builder", span = Span::mixed_site()),
        kind: if contains_yield(&input.body.statements) {
            BlockKind::Sequence
        } else {
            BlockKind::Value
        },
    };
    let body = lower_builder(&input.body.statements, &context);
    let builder = context.builder;
    let builder_expression = input.builder;
    let crate_path = letbang_path();

    quote! {
        {
            #[allow(unused_imports)]
            use #crate_path::{Builder as _, MergeBuilder as _};
            let #builder = #builder_expression;
            #builder.run(#builder.delay(move || {
                #body
            }))
        }
    }
}
