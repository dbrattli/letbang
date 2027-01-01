use syn::parse::{Parse, ParseStream};
use syn::{braced, parse_quote_spanned, Expr, Ident, Pat, Token, Type};

use crate::control_flow::reject_escapes;
use crate::flow::{always_returns, contains_yield, end_without_value};

const MISPLACED_AND: &str = "`and!` must directly follow a `let!` or another `and!`";

const MISPLACED_RETURN_TYPE: &str =
    "a return type can only be at the start of a `result!` or `async_result!` block";

const MISSING_WITH: &str = "expected `with` and a handler after the body of `try!`";

const UNKNOWN_STATEMENT: &str = "expected `let`, `let!`, `do!`, `while!`, `for!`, `if`, `match`, \
`match!`, `try!`, `yield`, `yield!`, `return`, `return!`, or an expression";

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatementKind {
    Let,
    Do,
    While,
    For,
    If,
    Match,
    Try,
    Return,
    Yield,
    And,
    Unknown,
}

/// The `pattern: Type = expression;` shared by `let`, `let!`, and `and!`.
pub(crate) struct Binding {
    pub(crate) pattern: Pat,
    pub(crate) annotation: Option<Type>,
    pub(crate) expression: Expr,
}

/// An `and!` binding, evaluated independently of the `let!` it follows.
pub(crate) struct AndBinding {
    pub(crate) keyword: Ident,
    pub(crate) binding: Binding,
}

/// An `if` or `else if`, with the statements to run when its condition holds.
pub(crate) struct Branch {
    pub(crate) condition: Expr,
    pub(crate) body: Vec<Statement>,
}

/// What a `match` or `match!` inspects.
pub(crate) enum Scrutinee {
    /// The value of an ordinary expression, for `match`.
    Value(Expr),
    /// The value that a step produces, for `match!`.
    Step(Expr),
}

/// A `match` arm, with the statements to run when its pattern matches.
pub(crate) struct Arm {
    pub(crate) pattern: Pat,
    pub(crate) guard: Option<Expr>,
    pub(crate) body: Vec<Statement>,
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
    /// An ordinary expression, run for its effect.
    Plain {
        expression: Expr,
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
    If {
        keyword: Token![if],
        branches: Vec<Branch>,
        otherwise: Option<Vec<Statement>>,
    },
    Match {
        keyword: Token![match],
        scrutinee: Scrutinee,
        arms: Vec<Arm>,
    },
    TryWith {
        body: Vec<Statement>,
        pattern: Pat,
        handler: Vec<Statement>,
    },
    Yield {
        keyword: Token![yield],
        value: Expr,
    },
    YieldFrom {
        keyword: Token![yield],
        sequence: Expr,
    },
    Return {
        value: Expr,
    },
    ReturnComputation {
        keyword: Token![return],
        computation: Expr,
    },
}

pub(crate) struct CeBody {
    pub(crate) statements: Vec<Statement>,
}

/// A block that may start with its return type, as in `-> Result<_, Error>;`.
pub(crate) struct TypedBody {
    pub(crate) returns: Option<Type>,
    pub(crate) body: CeBody,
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
        "if" => StatementKind::If,
        "match" => StatementKind::Match,
        "try" => StatementKind::Try,
        "return" => StatementKind::Return,
        "yield" => StatementKind::Yield,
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

fn parse_plain(input: ParseStream<'_>) -> syn::Result<Statement> {
    let start = input.cursor();
    let expression = parse_embedded(input).map_err(|error| {
        if input.cursor() == start {
            input.error(UNKNOWN_STATEMENT)
        } else {
            error
        }
    })?;
    input.parse::<Token![;]>()?;
    Ok(Statement::Plain { expression })
}

fn parse_return_computation(input: ParseStream<'_>) -> syn::Result<Statement> {
    let keyword = input.parse::<Token![return]>()?;
    input.parse::<Token![!]>()?;
    let computation = parse_embedded(input)?;
    input.parse::<Token![;]>()?;
    Ok(Statement::ReturnComputation {
        keyword,
        computation,
    })
}

fn parse_return(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![return]>()?;
    let value = parse_embedded(input)?;
    input.parse::<Token![;]>()?;
    Ok(Statement::Return { value })
}

fn parse_yield(input: ParseStream<'_>) -> syn::Result<Statement> {
    let keyword = input.parse::<Token![yield]>()?;
    let from_sequence = input.parse::<Option<Token![!]>>()?.is_some();
    let expression = parse_embedded(input)?;
    input.parse::<Token![;]>()?;
    Ok(if from_sequence {
        Statement::YieldFrom {
            keyword,
            sequence: expression,
        }
    } else {
        Statement::Yield {
            keyword,
            value: expression,
        }
    })
}

fn parse_try_with(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![try]>()?;
    input.parse::<Token![!]>()?;

    let try_content;
    braced!(try_content in input);
    let body = try_content.parse::<CeBody>()?;

    if !input
        .cursor()
        .ident()
        .is_some_and(|(ident, _)| ident == "with")
    {
        return Err(input.error(MISSING_WITH));
    }
    input.parse::<Ident>()?;
    let pattern = input.call(Pat::parse_single)?;
    input.parse::<Token![=>]>()?;

    let handler_content;
    braced!(handler_content in input);
    let handler = handler_content.parse::<CeBody>()?;

    Ok(Statement::TryWith {
        body: body.statements,
        pattern,
        handler: handler.statements,
    })
}

/// Where a statement is, which decides whether it can end the block.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Block,
    Loop,
}

fn parse_statements(input: ParseStream<'_>, place: Place) -> syn::Result<Vec<Statement>> {
    let mut statements = Vec::new();

    while !input.is_empty() {
        let is_try = statement_kind(input) == StatementKind::Try;
        statements.push(parse_statement(input, place)?);

        if !input.is_empty() && (is_try || always_returns(&statements)) {
            return Err(input.error("nothing can follow a `return`, `return!`, or `try!`"));
        }
    }

    Ok(statements)
}

fn parse_braced(input: ParseStream<'_>, place: Place) -> syn::Result<Vec<Statement>> {
    let content;
    braced!(content in input);
    parse_statements(&content, place)
}

fn parse_branch(input: ParseStream<'_>, place: Place) -> syn::Result<Branch> {
    input.parse::<Token![if]>()?;
    let condition = parse_embedded_before_brace(input)?;
    let body = parse_braced(input, place)?;
    Ok(Branch { condition, body })
}

fn parse_if(input: ParseStream<'_>, place: Place) -> syn::Result<Statement> {
    let keyword = input.fork().parse::<Token![if]>()?;
    let mut branches = vec![parse_branch(input, place)?];
    let mut otherwise = None;

    while otherwise.is_none() && input.parse::<Option<Token![else]>>()?.is_some() {
        if input.peek(Token![if]) {
            branches.push(parse_branch(input, place)?);
        } else {
            otherwise = Some(parse_braced(input, place)?);
        }
    }

    Ok(Statement::If {
        keyword,
        branches,
        otherwise,
    })
}

fn parse_guard(input: ParseStream<'_>) -> syn::Result<Option<Expr>> {
    match input.parse::<Option<Token![if]>>()? {
        Some(_) => parse_embedded(input).map(Some),
        None => Ok(None),
    }
}

fn parse_arm(input: ParseStream<'_>, place: Place) -> syn::Result<Arm> {
    let pattern = input.call(Pat::parse_multi_with_leading_vert)?;
    let guard = parse_guard(input)?;
    input.parse::<Token![=>]>()?;
    if !input.peek(syn::token::Brace) {
        return Err(input.error("the steps of a `match` arm must be in braces"));
    }
    let body = parse_braced(input, place)?;
    input.parse::<Option<Token![,]>>()?;
    Ok(Arm {
        pattern,
        guard,
        body,
    })
}

fn parse_match(input: ParseStream<'_>, place: Place) -> syn::Result<Statement> {
    let keyword = input.parse::<Token![match]>()?;
    let runs_step = input.parse::<Option<Token![!]>>()?.is_some();
    let expression = parse_embedded_before_brace(input)?;
    let scrutinee = if runs_step {
        Scrutinee::Step(expression)
    } else {
        Scrutinee::Value(expression)
    };
    let content;
    braced!(content in input);
    let mut arms = Vec::new();

    while !content.is_empty() {
        arms.push(parse_arm(&content, place)?);
    }

    Ok(Statement::Match {
        keyword,
        scrutinee,
        arms,
    })
}

fn parse_while(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![while]>()?;
    input.parse::<Token![!]>()?;
    let condition = parse_embedded_before_brace(input)?;
    let body = parse_braced(input, Place::Loop)?;
    Ok(Statement::While { condition, body })
}

fn parse_for(input: ParseStream<'_>) -> syn::Result<Statement> {
    input.parse::<Token![for]>()?;
    input.parse::<Token![!]>()?;
    let pattern = input.call(Pat::parse_single)?;
    input.parse::<Token![in]>()?;
    let iterable = parse_embedded_before_brace(input)?;
    let body = parse_braced(input, Place::Loop)?;
    Ok(Statement::For {
        pattern,
        iterable,
        body,
    })
}

fn parse_statement(input: ParseStream<'_>, place: Place) -> syn::Result<Statement> {
    match statement_kind(input) {
        StatementKind::Let if input.peek2(Token![!]) => parse_bind(input),
        StatementKind::Let => parse_let(input),
        StatementKind::Do if input.peek2(Token![!]) => parse_do(input),
        StatementKind::While if input.peek2(Token![!]) => parse_while(input),
        StatementKind::For if input.peek2(Token![!]) => parse_for(input),
        StatementKind::If => parse_if(input, place),
        StatementKind::Match => parse_match(input, place),
        StatementKind::Yield => parse_yield(input),
        StatementKind::And => Err(input.error(MISPLACED_AND)),
        StatementKind::Return | StatementKind::Try if place == Place::Loop => {
            Err(input.error("loop bodies cannot contain `return`, `return!`, or `try!`"))
        }
        StatementKind::Try if input.peek2(Token![!]) => parse_try_with(input),
        StatementKind::Return if input.peek2(Token![!]) => parse_return_computation(input),
        StatementKind::Return => parse_return(input),
        StatementKind::Unknown if input.peek(Token![->]) => Err(input.error(MISPLACED_RETURN_TYPE)),
        StatementKind::Unknown => parse_plain(input),
        _ => Err(input.error(UNKNOWN_STATEMENT)),
    }
}

impl Parse for CeBody {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut statements = parse_statements(input, Place::Block)?;

        if contains_yield(&statements) || always_returns(&statements) {
            return Ok(Self { statements });
        }
        let Some(end) = end_without_value(&statements) else {
            return Err(input.error(
                "expected a final `return ...;`, `return! ...;`, or `try!` form, \
                or an `if` and `else`, or a `match`, whose branches all end in one",
            ));
        };
        statements.push(Statement::Return {
            value: parse_quote_spanned!(end=> ()),
        });

        Ok(Self { statements })
    }
}

impl Parse for TypedBody {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let returns = if input.parse::<Option<Token![->]>>()?.is_some() {
            let returns = input.parse()?;
            input.parse::<Token![;]>()?;
            Some(returns)
        } else {
            None
        };
        let body = input.parse()?;
        Ok(Self { returns, body })
    }
}

/// Parses the body of a `seq!` block, which needs no final `return`.
pub(crate) fn parse_sequence(input: ParseStream<'_>) -> syn::Result<Vec<Statement>> {
    parse_statements(input, Place::Block)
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
    fn a_block_can_start_with_its_return_type() {
        let parse = |source| syn::parse_str::<TypedBody>(source).map(|body| body.returns.is_some());

        assert!(parse("-> Result<_, E>; return 1;").unwrap());
        assert!(!parse("return 1;").unwrap());
        assert!(parse("-> Result<_, E> return 1;").is_err());
        assert!(parse("return 1; -> Result<_, E>;").is_err());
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
            "f(x?); return 1;",
            "while! x? { do! y; } return 1;",
            "if x? { do! y; } return 1;",
            "match x? { y => { do! y; } } return 1;",
            "match! x? { y => { do! y; } } return 1;",
            "match x { y if y? => { do! y; } } return 1;",
            "for! i in x? { do! y; } return 1;",
            "yield x?;",
            "yield! x?;",
            "return x?;",
            "return! x?;",
        ] {
            assert!(
                parse_error(source).starts_with("`?` would exit"),
                "{source}"
            );
        }
    }

    #[test]
    fn only_blocks_that_yield_may_omit_a_final_return() {
        for source in [
            "yield 1;",
            "yield! xs; let a = 1;",
            "for! x in xs { while! y { yield x; } }",
            "try! { yield 1; } with e => { yield 2; }",
        ] {
            assert!(syn::parse_str::<CeBody>(source).is_ok(), "{source}");
        }
        assert!(parse_error("let! x = xs;").contains("expected a final"));
    }

    #[test]
    fn a_block_without_a_value_may_omit_the_final_return() {
        for source in [
            "do! x;",
            "f(x);",
            "x += 1;",
            "for! x in xs { do! x; }",
            "while! x { f(); }",
            "if x { do! y; }",
            "match x { 1 => { do! y; } _ => {} }",
            "if x { return (); } do! y;",
            "try! { do! x; } with e => { f(e); }",
        ] {
            let body = syn::parse_str::<CeBody>(source).unwrap();
            assert!(always_returns(&body.statements), "{source}");
        }
        for source in [
            "",
            "let x = 1;",
            "do! x; let! y = z;",
            "if x { return (); }",
        ] {
            assert!(parse_error(source).contains("expected a final"), "{source}");
        }
    }

    #[test]
    fn a_block_can_end_in_an_if_whose_branches_all_return() {
        for source in [
            "if x { return 1; } else { return 2; }",
            "if x { return 1; } else if y { return! z; } else { try! { return 1; } with e => { return 2; } }",
            "if x { return 1; } return 2;",
            "if let Some(y) = x { do! y; } return 2;",
            "if x { yield 1; }",
            "match x { 1 | 2 => { return 1; } y if y > 3 => { return y; }, _ => { return! z; } }",
            "match! x { Some(y) => { return y; } None => { return 1; } }",
        ] {
            assert!(syn::parse_str::<CeBody>(source).is_ok(), "{source}");
        }
        for source in [
            "if x { return 1; }",
            "if x { return 1; } else if y { return 2; }",
            "if x { return 1; } else { do! y; }",
            "match x { 1 => { return 1; } _ => {} }",
        ] {
            assert!(parse_error(source).contains("expected a final"), "{source}");
        }
    }

    #[test]
    fn a_form_without_its_exclamation_mark_is_rejected() {
        for source in [
            "do x; return 1;",
            "while x { do! y; } return 1;",
            "for x in y { do! z; } return 1;",
            "try { return 1; } with e => { return 2; }",
        ] {
            assert_eq!(parse_error(source), UNKNOWN_STATEMENT, "{source}");
        }
    }

    #[test]
    fn a_try_needs_a_handler() {
        for source in [
            "try! { return 1; } catch e => { return 2; }",
            "try! { return 1; }",
        ] {
            assert!(parse_error(source).ends_with(MISSING_WITH), "{source}");
        }
    }

    #[test]
    fn unreachable_statements_are_rejected() {
        for source in [
            "return 1; return 2;",
            "if x { return 1; } else { return 2; } return 3;",
            "if x { return 1; let y = 2; } return 3;",
            "try! { yield 1; } with e => { yield 2; } yield 3;",
        ] {
            assert!(
                parse_error(source).starts_with("nothing can follow"),
                "{source}"
            );
        }
        assert!(parse_error("for! x in y { if x { return 1; } } return 2;")
            .starts_with("loop bodies cannot contain"));
    }
}
