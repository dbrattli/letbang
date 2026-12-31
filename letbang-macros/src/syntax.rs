use proc_macro2::TokenStream as TokenStream2;
use quote::{quote, ToTokens};
use syn::parse::{Parse, ParseStream};
use syn::{braced, Expr, Ident, Pat, Token, Type};

use crate::control_flow::reject_escapes;

const MISPLACED_AND: &str = "`and!` must directly follow a `let!` or another `and!`";

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatementKind {
    Let,
    Do,
    While,
    For,
    Try,
    Return,
    And,
    Unknown,
}

/// The `pattern: Type = expression;` shared by `let`, `let!`, and `and!`.
pub(crate) struct Binding {
    pub(crate) pattern: Pat,
    pub(crate) annotation: Option<Type>,
    pub(crate) expression: Expr,
}

/// Declares a binding's pattern, initialized with `value`.
pub(crate) fn declare(binding: &Binding, value: &impl ToTokens) -> TokenStream2 {
    let Binding {
        pattern,
        annotation,
        ..
    } = binding;
    let annotation = annotation.as_ref().map(|annotation| quote!(: #annotation));
    quote! { let #pattern #annotation = #value; }
}

/// An `and!` binding, evaluated independently of the `let!` it follows.
pub(crate) struct AndBinding {
    pub(crate) keyword: Ident,
    pub(crate) binding: Binding,
}

pub(crate) enum Statement {
    Let(Binding),
    Bind {
        binding: Binding,
        and_bindings: Vec<AndBinding>,
    },
    Do {
        computation: Expr,
    },
    While {
        condition: Expr,
        body: Vec<Statement>,
    },
    For {
        pattern: Pat,
        iterable: Expr,
        body: Vec<Statement>,
    },
    TryWith {
        body: Vec<Statement>,
        pattern: Pat,
        handler: Vec<Statement>,
    },
    Return {
        value: Expr,
    },
    ReturnComputation {
        computation: Expr,
    },
}

pub(crate) struct CeBody {
    pub(crate) statements: Vec<Statement>,
}

fn ensure_final(input: ParseStream<'_>) -> syn::Result<()> {
    if input.is_empty() {
        Ok(())
    } else {
        Err(input.error("`return` and `return!` must be the final statement"))
    }
}

fn statement_kind(input: ParseStream<'_>) -> StatementKind {
    let Some((ident, _)) = input.cursor().ident() else {
        return StatementKind::Unknown;
    };

    match ident.to_string().as_str() {
        "let" => StatementKind::Let,
        "do" => StatementKind::Do,
        "while" => StatementKind::While,
        "for" => StatementKind::For,
        "try" => StatementKind::Try,
        "return" => StatementKind::Return,
        "and" => StatementKind::And,
        _ => StatementKind::Unknown,
    }
}

/// Parses an expression that lowering will place inside a generated closure.
fn parse_embedded(input: ParseStream<'_>) -> syn::Result<Expr> {
    let expression = input.parse::<Expr>()?;
    reject_escapes(&expression)?;
    Ok(expression)
}

/// Like `parse_embedded`, for expressions followed by a braced body.
fn parse_embedded_before_brace(input: ParseStream<'_>) -> syn::Result<Expr> {
    let expression = input.call(Expr::parse_without_eager_brace)?;
    reject_escapes(&expression)?;
    Ok(expression)
}

fn parse_annotation(input: ParseStream<'_>) -> syn::Result<Option<Type>> {
    if !input.peek(Token![:]) {
        return Ok(None);
    }
    input.parse::<Token![:]>()?;
    input.parse().map(Some)
}

fn parse_binding(input: ParseStream<'_>) -> syn::Result<Binding> {
    let pattern = input.call(Pat::parse_single)?;
    let annotation = parse_annotation(input)?;
    input.parse::<Token![=]>()?;
    let expression = parse_embedded(input)?;
    input.parse::<Token![;]>()?;
    Ok(Binding {
        pattern,
        annotation,
        expression,
    })
}

fn parse_let(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![let]>()?;
    parse_binding(input).map(Statement::Let)
}

fn at_and_binding(input: ParseStream<'_>) -> bool {
    statement_kind(input) == StatementKind::And && input.peek2(Token![!])
}

fn parse_and_binding(input: ParseStream<'_>) -> syn::Result<AndBinding> {
    let keyword = input.parse::<Ident>()?;
    input.parse::<Token![!]>()?;
    let binding = parse_binding(input)?;
    Ok(AndBinding { keyword, binding })
}

fn parse_bind(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![let]>()?;
    input.parse::<Token![!]>()?;
    let binding = parse_binding(input)?;
    let mut and_bindings = Vec::new();

    while at_and_binding(input) {
        and_bindings.push(parse_and_binding(input)?);
    }

    Ok(Statement::Bind {
        binding,
        and_bindings,
    })
}

fn parse_do(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![do]>()?;
    input.parse::<Token![!]>()?;
    let computation = parse_embedded(input)?;
    input.parse::<Token![;]>()?;
    Ok(Statement::Do { computation })
}

fn parse_return_computation(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![return]>()?;
    input.parse::<Token![!]>()?;
    let computation = parse_embedded(input)?;
    input.parse::<Token![;]>()?;
    ensure_final(input)?;
    Ok(Statement::ReturnComputation { computation })
}

fn parse_return(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![return]>()?;
    let value = parse_embedded(input)?;
    input.parse::<Token![;]>()?;
    ensure_final(input)?;
    Ok(Statement::Return { value })
}

fn parse_try_with(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![try]>()?;
    input.parse::<Token![!]>()?;

    let try_content;
    braced!(try_content in input);
    let body = try_content.parse::<CeBody>()?;

    let with = input.parse::<syn::Ident>()?;
    if with != "with" {
        return Err(input.error("expected `with`"));
    }
    let pattern = input.call(Pat::parse_single)?;
    input.parse::<Token![=>]>()?;

    let handler_content;
    braced!(handler_content in input);
    let handler = handler_content.parse::<CeBody>()?;

    if !input.is_empty() {
        return Err(input.error("`try!` must be the final statement"));
    }

    Ok(Statement::TryWith {
        body: body.statements,
        pattern,
        handler: handler.statements,
    })
}

fn parse_loop_body(input: ParseStream<'_>) -> syn::Result<Vec<Statement>> {
    let content;
    braced!(content in input);
    let mut statements = Vec::new();

    while !content.is_empty() {
        statements.push(parse_loop_statement(&content)?);
    }

    Ok(statements)
}

fn parse_while(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![while]>()?;
    input.parse::<Token![!]>()?;
    let condition = parse_embedded_before_brace(input)?;
    let body = parse_loop_body(input)?;
    Ok(Statement::While { condition, body })
}

fn parse_for(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![for]>()?;
    input.parse::<Token![!]>()?;
    let pattern = input.call(Pat::parse_single)?;
    input.parse::<Token![in]>()?;
    let iterable = parse_embedded_before_brace(input)?;
    let body = parse_loop_body(input)?;
    Ok(Statement::For {
        pattern,
        iterable,
        body,
    })
}

fn parse_loop_statement(input: ParseStream<'_>) -> syn::Result<Statement> {
    match statement_kind(input) {
        StatementKind::Let if input.peek2(Token![!]) => parse_bind(input),
        StatementKind::Let => parse_let(input),
        StatementKind::Do if input.peek2(Token![!]) => parse_do(input),
        StatementKind::While if input.peek2(Token![!]) => parse_while(input),
        StatementKind::For if input.peek2(Token![!]) => parse_for(input),
        StatementKind::And => Err(input.error(MISPLACED_AND)),
        _ => Err(input.error("loop bodies support `let`, `let!`, `do!`, `while!`, and `for!`")),
    }
}

fn parse_statement(input: ParseStream<'_>) -> syn::Result<Statement> {
    match statement_kind(input) {
        StatementKind::Let if input.peek2(Token![!]) => parse_bind(input),
        StatementKind::Let => parse_let(input),
        StatementKind::Do if input.peek2(Token![!]) => parse_do(input),
        StatementKind::While if input.peek2(Token![!]) => parse_while(input),
        StatementKind::For if input.peek2(Token![!]) => parse_for(input),
        StatementKind::Try if input.peek2(Token![!]) => parse_try_with(input),
        StatementKind::Return if input.peek2(Token![!]) => parse_return_computation(input),
        StatementKind::Return => parse_return(input),
        StatementKind::And => Err(input.error(MISPLACED_AND)),
        _ => Err(input.error(
            "expected `let`, `let!`, `do!`, `while!`, `for!`, `try!`, `return`, or `return!`",
        )),
    }
}

impl Parse for CeBody {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut statements = Vec::new();

        while !input.is_empty() {
            statements.push(parse_statement(input)?);
        }

        if !matches!(
            statements.last(),
            Some(Statement::Return { .. })
                | Some(Statement::ReturnComputation { .. })
                | Some(Statement::TryWith { .. })
        ) {
            return Err(
                input.error("expected a final `return ...;`, `return! ...;`, or `try!` form")
            );
        }

        Ok(Self { statements })
    }
}

pub(crate) struct BuilderInput {
    pub(crate) builder: Expr,
    pub(crate) body: CeBody,
}

impl Parse for BuilderInput {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let builder = input.parse::<Expr>()?;
        input.parse::<Token![;]>()?;
        let body = input.parse::<CeBody>()?;
        Ok(Self { builder, body })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_error(source: &str) -> String {
        match syn::parse_str::<CeBody>(source) {
            Ok(_) => panic!("expected a parse error"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn and_bindings_are_grouped_with_their_let() {
        let body =
            syn::parse_str::<CeBody>("let! a = x; and! b = y; and! c = z; let! d = w; return a;")
                .unwrap();
        let group_sizes: Vec<_> = body
            .statements
            .iter()
            .filter_map(|statement| match statement {
                Statement::Bind { and_bindings, .. } => Some(and_bindings.len()),
                _ => None,
            })
            .collect();

        assert_eq!(group_sizes, [2, 0]);
    }

    #[test]
    fn misplaced_and_is_rejected() {
        assert_eq!(parse_error("and! a = x; return a;"), MISPLACED_AND);
        assert_eq!(parse_error("do! x; and! a = y; return a;"), MISPLACED_AND);
        assert_eq!(
            parse_error("for! i in xs { and! a = y; } return 1;"),
            MISPLACED_AND
        );
    }

    #[test]
    fn escapes_are_rejected_in_every_expression_position() {
        for source in [
            "let a = x?; return a;",
            "let! a = x?; return a;",
            "let! a = x; and! b = y?; return a;",
            "do! x?; return 1;",
            "while! x? { do! y; } return 1;",
            "for! i in x? { do! y; } return 1;",
            "return x?;",
            "return! x?;",
        ] {
            assert!(
                parse_error(source).starts_with("`?` would exit"),
                "{source}"
            );
        }
    }
}
