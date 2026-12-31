use syn::parse::{Parse, ParseStream};
use syn::{braced, Expr, Pat, Token};

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatementKind {
    Let,
    Do,
    While,
    For,
    Try,
    Return,
    Unknown,
}

pub(crate) enum Statement {
    Bind {
        pattern: Pat,
        computation: Expr,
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
        _ => StatementKind::Unknown,
    }
}

fn parse_bind(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![let]>()?;
    input.parse::<Token![!]>()?;
    let pattern = input.call(Pat::parse_single)?;
    input.parse::<Token![=]>()?;
    let computation = input.parse::<Expr>()?;
    input.parse::<Token![;]>()?;
    Ok(Statement::Bind {
        pattern,
        computation,
    })
}

fn parse_do(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![do]>()?;
    input.parse::<Token![!]>()?;
    let computation = input.parse::<Expr>()?;
    input.parse::<Token![;]>()?;
    Ok(Statement::Do { computation })
}

fn parse_return_computation(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![return]>()?;
    input.parse::<Token![!]>()?;
    let computation = input.parse::<Expr>()?;
    input.parse::<Token![;]>()?;
    ensure_final(input)?;
    Ok(Statement::ReturnComputation { computation })
}

fn parse_return(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![return]>()?;
    let value = input.parse::<Expr>()?;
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
    let condition = input.call(Expr::parse_without_eager_brace)?;
    let body = parse_loop_body(input)?;
    Ok(Statement::While { condition, body })
}

fn parse_for(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![for]>()?;
    input.parse::<Token![!]>()?;
    let pattern = input.call(Pat::parse_single)?;
    input.parse::<Token![in]>()?;
    let iterable = input.call(Expr::parse_without_eager_brace)?;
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
        StatementKind::Do if input.peek2(Token![!]) => parse_do(input),
        StatementKind::While if input.peek2(Token![!]) => parse_while(input),
        StatementKind::For if input.peek2(Token![!]) => parse_for(input),
        _ => Err(input.error("loop bodies support `let!`, `do!`, `while!`, and `for!`")),
    }
}

fn parse_statement(input: ParseStream<'_>) -> syn::Result<Statement> {
    match statement_kind(input) {
        StatementKind::Let if input.peek2(Token![!]) => parse_bind(input),
        StatementKind::Do if input.peek2(Token![!]) => parse_do(input),
        StatementKind::While if input.peek2(Token![!]) => parse_while(input),
        StatementKind::For if input.peek2(Token![!]) => parse_for(input),
        StatementKind::Try if input.peek2(Token![!]) => parse_try_with(input),
        StatementKind::Return if input.peek2(Token![!]) => parse_return_computation(input),
        StatementKind::Return => parse_return(input),
        _ => {
            Err(input
                .error("expected `let!`, `do!`, `while!`, `for!`, `try!`, `return`, or `return!`"))
        }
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
