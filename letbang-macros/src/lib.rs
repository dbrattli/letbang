use proc_macro::TokenStream;
use syn::parse_macro_input;

mod binding_group;
mod builder_lowering;
mod choice;
mod control_flow;
mod crate_path;
mod direct_lowering;
mod flow;
mod syntax;
mod unit_step;
mod validation_group;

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

/// Validates in steps, collecting every error of those joined by `and!`.
///
/// Steps can be a `Result<T, E>` or a `Validation<T, E>`, and the block is a
/// `Validation<T, E>`. A failure stops the block once its group is done.
#[proc_macro]
pub fn validation(input: TokenStream) -> TokenStream {
    let body = parse_macro_input!(input as syntax::CeBody);
    direct_lowering::expand_direct(body, direct_lowering::DirectKind::Validation).into()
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

/// Validates in asynchronous steps, as a future of a `Validation`.
///
/// Steps can be any futures of a `Result<T, E>` or a `Validation<T, E>`. Those joined
/// by `and!` run concurrently, and all of them finish, so that every error is
/// collected. A failure stops the block once its group is done. The block takes
/// ownership of the variables it uses, like `async_result!`.
#[proc_macro]
pub fn async_validation(input: TokenStream) -> TokenStream {
    let body = parse_macro_input!(input as syntax::CeBody);
    direct_lowering::expand_direct(body, direct_lowering::DirectKind::AsyncValidation).into()
}

#[proc_macro]
pub fn builder(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as syntax::BuilderInput);
    builder_lowering::expand_builder(input).into()
}
