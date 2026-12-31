use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::{format_ident, quote, quote_spanned};
use syn::{Expr, Pat};

use crate::syntax::{AndBinding, BuilderInput, Statement};

struct BuilderContext {
    builder: Ident,
    crate_path: TokenStream2,
}

impl BuilderContext {
    /// The builder variable, with errors about it reported at `location`.
    fn builder_at(&self, location: Span) -> Ident {
        let mut builder = self.builder.clone();
        builder.set_span(builder.span().located_at(location));
        builder
    }
}

fn letbang_path() -> TokenStream2 {
    match proc_macro_crate::crate_name("letbang") {
        Ok(proc_macro_crate::FoundCrate::Name(name)) => {
            let ident = Ident::new(&name, Span::call_site());
            quote!(::#ident)
        }
        // `Itself` also covers this package's examples and doctests, where
        // `crate` is not letbang. To use `builder!` within the library itself,
        // add `extern crate self as letbang;` to its root.
        Ok(proc_macro_crate::FoundCrate::Itself) | Err(_) => quote!(::letbang),
    }
}

/// Merges a `let!`/`and!` group into one computation and one matching pattern.
///
/// Groups nest to the right: `a, b, c` becomes `merge(a, merge(b, c))`, bound
/// by `(a, (b, c))`. Computations are still evaluated in source order.
fn lower_binding_group(
    pattern: &Pat,
    computation: &Expr,
    and_bindings: &[AndBinding],
    context: &BuilderContext,
) -> (TokenStream2, TokenStream2) {
    let Some((next, remaining)) = and_bindings.split_first() else {
        return (quote!(#pattern), quote!(#computation));
    };
    let builder = context.builder_at(next.keyword.span());
    let crate_path = &context.crate_path;
    let (rest_pattern, rest_computation) =
        lower_binding_group(&next.pattern, &next.computation, remaining, context);

    (
        quote! { (#pattern, #rest_pattern) },
        quote_spanned! {next.keyword.span()=>
            #crate_path::MergeBuilder::merge(#builder, #computation, #rest_computation)
        },
    )
}

fn lower_for(
    pattern: &Pat,
    iterable: &Expr,
    body: &[Statement],
    rest: TokenStream2,
    context: &BuilderContext,
) -> TokenStream2 {
    let builder = &context.builder;
    let crate_path = &context.crate_path;
    let item = format_ident!("__ce_item", span = Span::mixed_site());
    let body = lower_builder_with_default(
        body,
        context,
        Some(quote! { #crate_path::Builder::return_(#builder, ()) }),
    );

    quote! {
        #crate_path::Builder::bind(
            #builder,
            #crate_path::Builder::for_(
                #builder,
                #iterable,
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
    let crate_path = &context.crate_path;
    let body = lower_builder_with_default(
        body,
        context,
        Some(quote! { #crate_path::Builder::return_(#builder, ()) }),
    );

    quote! {
        #crate_path::Builder::bind(
            #builder,
            #crate_path::Builder::while_(
                #builder,
                move || #condition,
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
    let crate_path = &context.crate_path;
    let protected = lower_builder(body, context);
    let handler = lower_builder(handler, context);
    let error = format_ident!("__ce_error", span = Span::mixed_site());

    quote! {
        #crate_path::Builder::try_with(
            #builder,
            #protected,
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
    let crate_path = &context.crate_path;
    let Some(statement) = statements.first() else {
        return default
            .unwrap_or_else(|| quote! { compile_error!("empty computational expression"); });
    };

    match statement {
        Statement::Bind {
            pattern,
            computation,
            and_bindings,
        } => {
            let (pattern, computation) =
                lower_binding_group(pattern, computation, and_bindings, context);
            let rest = lower_builder_with_default(&statements[1..], context, default.clone());
            let value = format_ident!("__ce_value", span = Span::mixed_site());

            quote! {
                #crate_path::Builder::bind(
                    #builder,
                    #computation,
                    move |#value| {
                        let #pattern = #value;
                        #rest
                    },
                )
            }
        }
        Statement::Do { computation } => {
            let rest = lower_builder_with_default(&statements[1..], context, default.clone());

            quote! {
                #crate_path::Builder::bind(#builder, #computation, move |_| #rest)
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
            quote! { #crate_path::Builder::return_(#builder, #value) }
        }
        Statement::ReturnComputation { computation } => quote! { #computation },
    }
}

pub(crate) fn expand_builder(input: BuilderInput) -> TokenStream2 {
    let context = BuilderContext {
        builder: format_ident!("__ce_builder", span = Span::mixed_site()),
        crate_path: letbang_path(),
    };
    let body = lower_builder(&input.body.statements, &context);
    let BuilderContext {
        builder,
        crate_path,
    } = context;
    let builder_expression = input.builder;

    quote! {
        {
            let #builder = #builder_expression;
            #crate_path::Builder::run(
                #builder,
                #crate_path::Builder::delay(#builder, move || {
                    #body
                }),
            )
        }
    }
}
