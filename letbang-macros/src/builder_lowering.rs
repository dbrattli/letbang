use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::{format_ident, quote, quote_spanned, ToTokens};
use syn::{Expr, Pat};

use crate::binding_group::{declare, merge_group, BindingGroup};
use crate::crate_path::letbang_path;
use crate::syntax::{BuilderInput, Statement};

struct BuilderContext {
    builder: Ident,
}

impl BuilderContext {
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
    rest: TokenStream2,
    context: &BuilderContext,
) -> TokenStream2 {
    let builder = &context.builder;
    let item = format_ident!("__ce_item", span = Span::mixed_site());
    let body = lower_builder_with_default(body, context, Some(quote! { #builder.return_(()) }));

    quote! {
        #builder.bind(#builder.for_(#iterable,
                move |#item| {
                    let #pattern = #item;
                    #body
                },
            ),
            move |_| #rest,
        )
    }
}

fn lower_while(
    condition: &Expr,
    body: &[Statement],
    rest: TokenStream2,
    context: &BuilderContext,
) -> TokenStream2 {
    let builder = &context.builder;
    let body = lower_builder_with_default(body, context, Some(quote! { #builder.return_(()) }));

    quote! {
        #builder.bind(#builder.while_(move || #condition,
                move || {
                    #body
                },
            ),
            move |_| #rest,
        )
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
    lower_builder_with_default(statements, context, None)
}

fn lower_builder_with_default(
    statements: &[Statement],
    context: &BuilderContext,
    default: Option<TokenStream2>,
) -> TokenStream2 {
    let builder = &context.builder;
    let Some(statement) = statements.first() else {
        return default
            .unwrap_or_else(|| quote! { compile_error!("empty computation expression"); });
    };

    match statement {
        Statement::Let(binding) => {
            let rest = lower_builder_with_default(&statements[1..], context, default);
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
            let rest = lower_builder_with_default(&statements[1..], context, default);

            quote! {
                #builder.bind(#computation, move |#value| { #declarations #rest })
            }
        }
        Statement::Do { computation } => {
            let rest = lower_builder_with_default(&statements[1..], context, default.clone());

            quote! {
                #builder.bind(#computation, move |_| #rest)
            }
        }
        Statement::While { condition, body } => {
            let rest = lower_builder_with_default(&statements[1..], context, default.clone());
            lower_while(condition, body, rest, context)
        }
        Statement::For {
            pattern,
            iterable,
            body,
        } => {
            let rest = lower_builder_with_default(&statements[1..], context, default.clone());
            lower_for(pattern, iterable, body, rest, context)
        }
        Statement::TryWith {
            body,
            pattern,
            handler,
        } => lower_try_with(body, pattern, handler, context),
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
