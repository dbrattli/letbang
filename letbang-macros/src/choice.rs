//! Generates an `if` or `match` around branches that have been lowered.

use proc_macro2::TokenStream as TokenStream2;
use quote::{quote, ToTokens};

use crate::syntax::{Arm, Branch};

/// An `if` that runs one of `bodies`, or `otherwise` if no condition holds.
pub(crate) fn choose_branch(
    branches: &[Branch],
    bodies: Vec<TokenStream2>,
    otherwise: TokenStream2,
) -> TokenStream2 {
    let conditions = branches.iter().map(|branch| &branch.condition);
    quote! { #(if #conditions { #bodies } else)* { #otherwise } }
}

/// A `match` that runs one of `bodies`.
pub(crate) fn choose_arm(
    scrutinee: &impl ToTokens,
    arms: &[Arm],
    bodies: Vec<TokenStream2>,
) -> TokenStream2 {
    let arms = arms.iter().zip(bodies).map(|(arm, body)| {
        let pattern = &arm.pattern;
        let guard = arm.guard.as_ref().map(|guard| quote! { if #guard });
        quote! { #pattern #guard => { #body } }
    });
    quote! { match #scrutinee { #(#arms)* } }
}
