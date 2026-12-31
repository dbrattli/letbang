//! Resolves the path of the `letbang` crate from the code using a macro.

use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::quote;

pub(crate) fn letbang_path() -> TokenStream2 {
    match proc_macro_crate::crate_name("letbang") {
        Ok(proc_macro_crate::FoundCrate::Name(name)) => {
            let ident = Ident::new(&name, Span::call_site());
            quote!(::#ident)
        }
        // `Itself` also covers this package's examples and doctests, where
        // `crate` is not letbang. To use the macros within the library itself,
        // add `extern crate self as letbang;` to its root.
        Ok(proc_macro_crate::FoundCrate::Itself) | Err(_) => quote!(::letbang),
    }
}
