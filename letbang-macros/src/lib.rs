use proc_macro::TokenStream;
use syn::parse_macro_input;

mod builder_lowering;
mod control_flow;
mod direct_lowering;
mod syntax;

#[proc_macro]
pub fn result(input: TokenStream) -> TokenStream {
    let body = parse_macro_input!(input as syntax::CeBody);
    direct_lowering::expand_direct(body, direct_lowering::DirectKind::Result).into()
}

#[proc_macro]
pub fn option(input: TokenStream) -> TokenStream {
    let body = parse_macro_input!(input as syntax::CeBody);
    direct_lowering::expand_direct(body, direct_lowering::DirectKind::Option).into()
}

#[proc_macro]
pub fn builder(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as syntax::BuilderInput);
    builder_lowering::expand_builder(input).into()
}
