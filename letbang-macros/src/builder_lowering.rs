use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::{format_ident, quote, quote_spanned, ToTokens};
use syn::spanned::Spanned;
use syn::{Expr, Pat};

use crate::binding_group::{declare, merge_group, BindingGroup};
use crate::choice::{choose_arm, choose_branch};
use crate::crate_path::letbang_path;
use crate::flow::{always_returns, contains_yield, may_return};
use crate::syntax::{AndBinding, Arm, Binding, BuilderInput, Scrutinee, Statement};
use crate::unit_step::{lower_plain, require_unit};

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

/// Lowers an `if` or `match`, which `choose` generates, and the statements after it.
///
/// Bodies that return do so from the closure around this code. The rest can then
/// follow the others once, instead of being copied into each of them.
fn lower_choice(
    keyword: Span,
    bodies: &[&[Statement]],
    remaining: &[Statement],
    context: &BuilderContext,
    choose: impl FnOnce(Vec<TokenStream2>) -> TokenStream2,
) -> TokenStream2 {
    let returns = |body: &&[Statement]| always_returns(body);
    if bodies.iter().any(|body| may_return(body) && !returns(body)) {
        return syn::Error::new(keyword, PARTIAL_RETURN).to_compile_error();
    }

    let lower = |body: &&[Statement]| lower_builder(body, context);
    if bodies.iter().all(returns) {
        return choose(bodies.iter().map(lower).collect());
    }
    if !bodies.iter().any(returns) {
        return context.then(choose(bodies.iter().map(lower).collect()), remaining);
    }

    let lower_or_return = |body: &&[Statement]| {
        let lowered = lower(body);
        if returns(body) {
            quote! { return #lowered; }
        } else {
            lowered
        }
    };
    let only_guards = bodies.iter().all(|body| returns(body) || body.is_empty());
    if only_guards {
        let guards = bodies.iter().map(|body| match body {
            [] => TokenStream2::new(),
            _ => lower_or_return(body),
        });
        let guards = choose(guards.collect());
        let rest = lower_builder(remaining, context);
        return quote! {{ #guards #rest }};
    }

    let chosen = choose(bodies.iter().map(lower_or_return).collect());
    let first = format_ident!("__ce_chosen", span = Span::mixed_site());
    let rest = context.then(quote!(#first), remaining);
    quote! {{
        let #first = #chosen;
        #rest
    }}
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

fn lower_bind(
    binding: &Binding,
    and_bindings: &[AndBinding],
    remaining: &[Statement],
    context: &BuilderContext,
) -> TokenStream2 {
    let builder = &context.builder;
    let value = format_ident!("__ce_value", span = Span::mixed_site());
    let merge = |span, left, right| {
        let builder = context.builder_at(span);
        quote_spanned! {span=> #builder.merge(#left, #right) }
    };
    let BindingGroup {
        computation,
        declarations,
    } = merge_group(binding, and_bindings, &value, &|step| quote!(#step), &merge);
    let rest = lower_builder(remaining, context);

    quote! {
        #builder.bind(#computation, move |#value| { #declarations #rest })
    }
}

fn lower_match(
    keyword: Span,
    scrutinee: &Scrutinee,
    arms: &[Arm],
    remaining: &[Statement],
    context: &BuilderContext,
) -> TokenStream2 {
    let bodies: Vec<_> = arms.iter().map(|arm| &arm.body[..]).collect();
    let lower = |matched: &dyn ToTokens| {
        lower_choice(keyword, &bodies, remaining, context, |bodies| {
            choose_arm(&matched, arms, bodies)
        })
    };
    match scrutinee {
        Scrutinee::Value(value) => lower(value),
        Scrutinee::Step(step) => {
            let builder = &context.builder;
            let matched = format_ident!("__ce_matched", span = Span::mixed_site());
            let chosen = lower(&matched);
            quote! { #builder.bind(#step, move |#matched| { #chosen }) }
        }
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
        } => lower_bind(binding, and_bindings, remaining, context),
        Statement::Do { computation } => {
            let rest = lower_builder(remaining, context);
            let location = Span::mixed_site().located_at(computation.span());
            let value = format_ident!("__ce_value", span = location);
            let check = require_unit(computation, &value);
            quote! { #builder.bind(#computation, move |#value| { #check #rest }) }
        }
        Statement::Plain { expression } => {
            let statement = lower_plain(expression);
            let rest = lower_builder(remaining, context);
            quote! {{ #statement #rest }}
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
        } => lower_match(keyword.span, scrutinee, arms, remaining, context),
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
        Statement::ReturnComputation {
            keyword,
            computation,
        } => {
            let builder = context.builder_at(keyword.span);
            quote_spanned! {keyword.span=> #builder.return_from(#computation) }
        }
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
