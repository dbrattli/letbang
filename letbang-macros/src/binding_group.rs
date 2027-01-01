//! Lowers a `let!` and the `and!` bindings that follow it.

use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::Expr;

use crate::syntax::{AndBinding, Binding};

/// A group merged into one computation, whose value the declarations take apart.
pub(crate) struct BindingGroup {
    pub(crate) computation: TokenStream2,
    pub(crate) declarations: TokenStream2,
}

/// Declares a binding's pattern, initialized with `value`.
pub(crate) fn declare(binding: &Binding, value: &TokenStream2) -> TokenStream2 {
    let Binding {
        pattern,
        annotation,
        ..
    } = binding;
    let annotation = annotation.as_ref().map(|annotation| quote!(: #annotation));
    quote! { let #pattern #annotation = #value; }
}

/// Every binding of a group, in source order.
pub(crate) fn group_bindings<'a>(
    binding: &'a Binding,
    and_bindings: &'a [AndBinding],
) -> impl Iterator<Item = &'a Binding> {
    std::iter::once(binding).chain(and_bindings.iter().map(|and_binding| &and_binding.binding))
}

/// Merges a group pairwise with `merge`, reading its result from `value`.
///
/// Groups nest to the right: `a, b, c` becomes `merge(a, merge(b, c))`, which is
/// taken apart one binding at a time so that each can have its own annotation.
/// Computations are still evaluated in source order. Each is first passed through
/// `prepare`. `merge` also receives the span of the `and!`, for reporting errors there.
pub(crate) fn merge_group(
    binding: &Binding,
    and_bindings: &[AndBinding],
    value: &Ident,
    prepare: &dyn Fn(&Expr) -> TokenStream2,
    merge: &dyn Fn(Span, TokenStream2, TokenStream2) -> TokenStream2,
) -> BindingGroup {
    let expression = prepare(&binding.expression);
    let Some((next, remaining)) = and_bindings.split_first() else {
        return BindingGroup {
            computation: expression,
            declarations: declare(binding, &quote!(#value)),
        };
    };
    let rest = merge_group(&next.binding, remaining, value, prepare, merge);
    let rest_declarations = rest.declarations;
    let first = format_ident!("__ce_first", span = Span::mixed_site());
    let declaration = declare(binding, &quote!(#first));

    BindingGroup {
        computation: merge(next.keyword.span(), expression, rest.computation),
        declarations: quote! {
            let (#first, #value) = #value;
            #declaration
            #rest_declarations
        },
    }
}
