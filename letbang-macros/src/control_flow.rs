//! Rejects control flow that would escape from an embedded Rust expression.
//!
//! Lowering places expressions inside generated closures, so `?`, `return`,
//! `break`, `continue`, and `.await` would act on a closure the user never
//! wrote. Arguments of nested macros such as `vec![x?]` are opaque tokens here
//! and are not checked.

use proc_macro2::Span;
use syn::visit::{self, Visit};
use syn::{Expr, Label, Lifetime};

const TRY: &str = "`?` would exit this block, not the enclosing function; use `let!` instead";
const RETURN: &str =
    "`return` cannot be used inside an expression, only as a statement of the block";
const LOOP_JUMP: &str = "`break` and `continue` cannot leave a computation expression's loop";
const AWAIT: &str =
    "`.await` is not supported here; use `let!` in an `async_result!` or `async_validation!` block";

/// Reports every escaping construct in `expression` as one combined error.
pub(crate) fn reject_escapes(expression: &Expr) -> syn::Result<()> {
    let mut finder = EscapeFinder::default();
    finder.visit_expr(expression);
    finder.error.map_or(Ok(()), Err)
}

#[derive(Default)]
struct EscapeFinder {
    /// Ordinary Rust loops and labeled blocks around the current expression.
    targets: Vec<JumpTarget>,
    error: Option<syn::Error>,
}

enum JumpTarget {
    Loop(Option<Lifetime>),
    Block(Lifetime),
}

impl JumpTarget {
    fn accepts(&self, label: Option<&Lifetime>) -> bool {
        match (self, label) {
            (Self::Loop(_), None) => true,
            (Self::Loop(Some(own)), Some(label)) | (Self::Block(own), Some(label)) => own == label,
            (Self::Loop(None), Some(_)) | (Self::Block(_), None) => false,
        }
    }
}

impl EscapeFinder {
    fn report(&mut self, span: Span, message: &str) {
        let error = syn::Error::new(span, message);
        match &mut self.error {
            Some(existing) => existing.combine(error),
            None => self.error = Some(error),
        }
    }

    fn check_jump(&mut self, span: Span, label: Option<&Lifetime>) {
        if !self.targets.iter().any(|target| target.accepts(label)) {
            self.report(span, LOOP_JUMP);
        }
    }

    fn visit_loop_body(&mut self, label: Option<&Label>, body: &syn::Block) {
        let label = label.map(|label| label.name.clone());
        self.targets.push(JumpTarget::Loop(label));
        self.visit_block(body);
        self.targets.pop();
    }
}

impl<'ast> Visit<'ast> for EscapeFinder {
    fn visit_expr_try(&mut self, node: &'ast syn::ExprTry) {
        self.report(node.question_token.span, TRY);
        visit::visit_expr_try(self, node);
    }

    fn visit_expr_return(&mut self, node: &'ast syn::ExprReturn) {
        self.report(node.return_token.span, RETURN);
        visit::visit_expr_return(self, node);
    }

    fn visit_expr_await(&mut self, node: &'ast syn::ExprAwait) {
        self.report(node.await_token.span, AWAIT);
        visit::visit_expr_await(self, node);
    }

    fn visit_expr_break(&mut self, node: &'ast syn::ExprBreak) {
        self.check_jump(node.break_token.span, node.label.as_ref());
        visit::visit_expr_break(self, node);
    }

    fn visit_expr_continue(&mut self, node: &'ast syn::ExprContinue) {
        self.check_jump(node.continue_token.span, node.label.as_ref());
    }

    fn visit_expr_loop(&mut self, node: &'ast syn::ExprLoop) {
        self.visit_loop_body(node.label.as_ref(), &node.body);
    }

    fn visit_expr_while(&mut self, node: &'ast syn::ExprWhile) {
        self.visit_expr(&node.cond);
        self.visit_loop_body(node.label.as_ref(), &node.body);
    }

    fn visit_expr_for_loop(&mut self, node: &'ast syn::ExprForLoop) {
        self.visit_expr(&node.expr);
        self.visit_loop_body(node.label.as_ref(), &node.body);
    }

    fn visit_expr_block(&mut self, node: &'ast syn::ExprBlock) {
        let Some(label) = &node.label else {
            return visit::visit_expr_block(self, node);
        };
        self.targets.push(JumpTarget::Block(label.name.clone()));
        self.visit_block(&node.block);
        self.targets.pop();
    }

    // These bodies are their own control-flow scope, so nothing in them escapes.
    fn visit_expr_closure(&mut self, _: &'ast syn::ExprClosure) {}
    fn visit_expr_async(&mut self, _: &'ast syn::ExprAsync) {}
    fn visit_expr_try_block(&mut self, _: &'ast syn::ExprTryBlock) {}
    fn visit_item(&mut self, _: &'ast syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn escapes(source: &str) -> Vec<String> {
        let expression = syn::parse_str(source).unwrap();
        match reject_escapes(&expression) {
            Ok(()) => Vec::new(),
            Err(errors) => errors.into_iter().map(|error| error.to_string()).collect(),
        }
    }

    #[test]
    fn escaping_control_flow_is_rejected() {
        assert_eq!(escapes("f(x?)"), [TRY]);
        assert_eq!(escapes("if x { return 1 } else { 2 }"), [RETURN]);
        assert_eq!(escapes("f(x).await"), [AWAIT]);
        assert_eq!(escapes("if x { break }"), [LOOP_JUMP]);
        assert_eq!(escapes("{ continue; }"), [LOOP_JUMP]);
        assert_eq!(escapes("loop { break 'outer; }"), [LOOP_JUMP]);
        assert_eq!(escapes("for i in xs? {}"), [TRY]);
        assert_eq!(escapes("while x? {}"), [TRY]);
        assert_eq!(escapes("while x { y?; }"), [TRY]);
    }

    #[test]
    fn every_escape_is_reported() {
        assert_eq!(escapes("(a?, b.await)"), [TRY, AWAIT]);
    }

    #[test]
    fn contained_control_flow_is_allowed() {
        for source in [
            "|x| { let y = f(x)?; return Some(y); }",
            "async { f().await? }",
            "loop { if x { break 1 } else { continue } }",
            "'a: loop { while y { break 'a; } }",
            "'a: { if x { break 'a 1 } 2 }",
            "{ fn g() -> Option<i32> { return Some(h()?); } g() }",
        ] {
            assert!(escapes(source).is_empty(), "{source}");
        }
    }
}
