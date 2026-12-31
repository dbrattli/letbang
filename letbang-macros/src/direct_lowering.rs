use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::{Expr, Pat};

use crate::syntax::{CeBody, Statement};

const UNSUPPORTED_AND: &str = "`and!` is not supported by `result!` or `option!`, which stop at \
the first failure; use `builder!` with `ValidationBuilder` to accumulate errors";

#[derive(Clone, Copy)]
pub(crate) enum DirectKind {
    Result,
    Option,
}

fn lower_while(
    condition: &Expr,
    body: &[Statement],
    rest: TokenStream2,
    kind: DirectKind,
) -> TokenStream2 {
    let body = lower_direct_with_default(body, kind, Some(quote!({})));

    quote! {
        while #condition {
            #body
        }
        #rest
    }
}

fn lower_for(
    pattern: &Pat,
    iterable: &Expr,
    body: &[Statement],
    rest: TokenStream2,
    kind: DirectKind,
) -> TokenStream2 {
    let body = lower_direct_with_default(body, kind, Some(quote!({})));

    quote! {
        for #pattern in #iterable {
            #body
        }
        #rest
    }
}

fn lower_try_with(
    body: &[Statement],
    pattern: &Pat,
    handler: &[Statement],
    kind: DirectKind,
) -> TokenStream2 {
    let protected = lower_direct(body, kind);
    let handler = lower_direct(handler, kind);
    let result = format_ident!("__ce_result", span = Span::mixed_site());
    let error = format_ident!("__ce_error", span = Span::mixed_site());

    match kind {
        DirectKind::Result => quote! {
            match (|| -> ::core::result::Result<_, _> { #protected })() {
                #result @ ::core::result::Result::Ok(_) => #result,
                ::core::result::Result::Err(#error) => {
                    let #pattern = #error;
                    (|| -> ::core::result::Result<_, _> { #handler })()
                }
            }
        },
        DirectKind::Option => quote! {
            match (|| -> ::core::option::Option<_> { #protected })() {
                #result @ ::core::option::Option::Some(_) => #result,
                ::core::option::Option::None => {
                    let #pattern = ();
                    (|| -> ::core::option::Option<_> { #handler })()
                }
            }
        },
    }
}

fn lower_direct(statements: &[Statement], kind: DirectKind) -> TokenStream2 {
    lower_direct_with_default(statements, kind, None)
}

fn lower_direct_with_default(
    statements: &[Statement],
    kind: DirectKind,
    default: Option<TokenStream2>,
) -> TokenStream2 {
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
            if let Some(binding) = and_bindings.first() {
                return syn::Error::new(binding.keyword.span(), UNSUPPORTED_AND).to_compile_error();
            }
            let rest = lower_direct_with_default(&statements[1..], kind, default.clone());
            let error = format_ident!("__ce_error", span = Span::mixed_site());

            match kind {
                DirectKind::Result => quote! {
                    match #computation {
                        ::core::result::Result::Ok(#pattern) => #rest,
                        ::core::result::Result::Err(#error) => {
                            return ::core::result::Result::Err(#error)
                        }
                    }
                },
                DirectKind::Option => quote! {
                    match #computation {
                        ::core::option::Option::Some(#pattern) => #rest,
                        ::core::option::Option::None => {
                            return ::core::option::Option::None
                        }
                    }
                },
            }
        }
        Statement::Do { computation } => {
            let rest = lower_direct_with_default(&statements[1..], kind, default.clone());
            let error = format_ident!("__ce_error", span = Span::mixed_site());

            match kind {
                DirectKind::Result => quote! {
                    match #computation {
                        ::core::result::Result::Ok(_) => #rest,
                        ::core::result::Result::Err(#error) => {
                            return ::core::result::Result::Err(#error)
                        }
                    }
                },
                DirectKind::Option => quote! {
                    match #computation {
                        ::core::option::Option::Some(_) => #rest,
                        ::core::option::Option::None => {
                            return ::core::option::Option::None
                        }
                    }
                },
            }
        }
        Statement::While { condition, body } => {
            let rest = lower_direct_with_default(&statements[1..], kind, default.clone());
            lower_while(condition, body, rest, kind)
        }
        Statement::For {
            pattern,
            iterable,
            body,
        } => {
            let rest = lower_direct_with_default(&statements[1..], kind, default.clone());
            lower_for(pattern, iterable, body, rest, kind)
        }
        Statement::TryWith {
            body,
            pattern,
            handler,
        } => lower_try_with(body, pattern, handler, kind),
        Statement::Return { value } => match kind {
            DirectKind::Result => quote! { ::core::result::Result::Ok(#value) },
            DirectKind::Option => quote! { ::core::option::Option::Some(#value) },
        },
        Statement::ReturnComputation { computation } => quote! { return #computation },
    }
}

pub(crate) fn expand_direct(body: CeBody, kind: DirectKind) -> TokenStream2 {
    let body = lower_direct(&body.statements, kind);

    match kind {
        DirectKind::Result => quote! {
            (|| -> ::core::result::Result<_, _> { #body })()
        },
        DirectKind::Option => quote! {
            (|| -> ::core::option::Option<_> { #body })()
        },
    }
}
