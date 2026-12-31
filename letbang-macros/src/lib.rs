use proc_macro::TokenStream;
use syn::parse_macro_input;

mod binding_group;
mod builder_lowering;
mod control_flow;
mod crate_path;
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

/// Runs asynchronous steps in order, as a future of a `Result`.
///
/// Steps can be any futures of a `Result`. Those joined by `and!` run
/// concurrently, and the first failure drops the unfinished ones. The block
/// takes ownership of the variables it uses, like `async move`, and its future
/// is `Send` when everything it holds is.
#[proc_macro]
pub fn async_result(input: TokenStream) -> TokenStream {
    let body = parse_macro_input!(input as syntax::CeBody);
    direct_lowering::expand_direct(body, direct_lowering::DirectKind::AsyncResult).into()
}

#[proc_macro]
pub fn builder(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as syntax::BuilderInput);
    builder_lowering::expand_builder(input).into()
}
