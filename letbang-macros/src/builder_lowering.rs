use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::{format_ident, quote, quote_spanned};
use syn::{Expr, Pat};

use crate::syntax::{declare, AndBinding, Binding, BuilderInput, Statement};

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

/// Merges a `let!`/`and!` group into one computation, bound to `value`.
///
/// Groups nest to the right: `a, b, c` becomes `merge(a, merge(b, c))`, which is
/// taken apart one binding at a time so that each can have its own annotation.
/// Computations are still evaluated in source order.
fn lower_binding_group(
    binding: &Binding,
    and_bindings: &[AndBinding],
    value: &Ident,
    context: &BuilderContext,
) -> (TokenStream2, TokenStream2) {
    let computation = &binding.expression;
    let Some((next, remaining)) = and_bindings.split_first() else {
        return (quote!(#computation), declare(binding, value));
    };
    let builder = context.builder_at(next.keyword.span());
    let first = format_ident!("__ce_first", span = Span::mixed_site());
    let declaration = declare(binding, &first);
    let (rest_computation, rest_declarations) =
        lower_binding_group(&next.binding, remaining, value, context);

    (
        quote_spanned! {next.keyword.span()=>
            #builder.merge(#computation, #rest_computation)
        },
        quote! {
            let (#first, #value) = #value;
            #declaration
            #rest_declarations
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
        #builder.try_with(#protected,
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
            let declaration = declare(binding, &binding.expression);
            quote! {{ #declaration #rest }}
        }
        Statement::Bind {
            binding,
            and_bindings,
        } => {
            let value = format_ident!("__ce_value", span = Span::mixed_site());
            let (computation, declarations) =
                lower_binding_group(binding, and_bindings, &value, context);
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
