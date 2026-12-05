use chumsky::{span::SimpleSpan};
use thiserror::Error;

use crate::{
    common::interner::Symbol, elaborator::{
        checker::type_checker::Type, context::Ctx, core_ast::{Expr, ExprToString}, data_types::GlobalId, evaluation::value::Val, read_back::ReadBackVal
    }
};

#[derive(Error, Debug)]
pub enum TypeError {
    #[error("Expected type '{expected}', found '{got}' instead")]
    ExpectedExpr {
        span: SimpleSpan,
        expected: String,
        got: String
    },
    #[error("Contructor is missing a return type")]
    DataConstructorReturnTypeMissing {
        span: SimpleSpan
    },
    #[error("Expected a type here")]
    ExpectedType {
        span: SimpleSpan
    },
    #[error("Too many arguments supplied at once, expected up to {expected} arguments")]
    TooManyArguments {
        span: SimpleSpan,
        expected: usize
    },
    #[error("Can't deduce the type of the expression. Add a type annotation")]
    MissingTypeHint {
        span: SimpleSpan
    },
    #[error("Constructor {ctr} does not belong to the family {fam}")]
    ConstructorNotInFamily {
        span: SimpleSpan,
        ctr: String,
        fam: String
    },
    #[error("Symbol '{sym}' is not a constructor")]
    ExpectedConstructor {
        span: SimpleSpan,
        sym: String
    },
    #[error("Constructor {ctr} of family {fam} is missing")]
    MissingFamilyConstructor {
        span: SimpleSpan,
        ctr: String,
        fam: String
    },
    #[error("Two branches with the same contructor")]
    DuplicateBranch {
        span_first: SimpleSpan,
        span_duplicate: SimpleSpan
    },
    #[error("Invalid number of fields in constructor, expected: {expected}, got: {got}")]
    InvalidFieldsNum {
        span: SimpleSpan,
        expected: usize,
        got: usize
    },
    #[error("This type annotation should be '{expected}'")]
    WrongAnnotation {
        span: SimpleSpan,
        expected: String
    },
    #[error("Branch '{name}' is impossible. Replace the body with 'never!'")]
    BranchImpossible {
        span: SimpleSpan,
        name: String
    },
    #[error("Branch '{name}' is possible and needs to have a body.")]
    MissingBranchBody {
        span: SimpleSpan,
        name: String
    },
    #[error("Cannot unify '{lhs}' with '{rhs}'")]
    CannotUnify {
        span: SimpleSpan,
        lhs: String,
        rhs: String
    },
    #[error("Unifying '{lhs}' with '{rhs}' is not implemented yet")]
    UnifyNotImplemented {
        span: SimpleSpan,
        lhs: String,
        rhs: String
    },
    #[error("Non-strictly positive occurrence of '{family}' in its own definition")]
    NonStrictlyPositive {
        span: SimpleSpan,
        family: String,
    },
    #[error("Return type of 'do' block can't depend on bound variable '{name}'")]
    DoEscape {
        span: SimpleSpan,
        name: String
    }
}

impl TypeError {
    pub fn expected_expr(
        ctx: &mut Ctx,
        span: SimpleSpan,
        expected: &Type<Expr>,
        got: &Type<Expr>
    ) -> Self {
        Self::ExpectedExpr {
            span,
            expected: expected.to_string(ctx),
            got: got.to_string(ctx)
        }
    }

    pub fn data_constructor_return_type_missing(span: SimpleSpan) -> Self {
        Self::DataConstructorReturnTypeMissing { span }
    }

    pub fn expected_type(span: SimpleSpan) -> Self {
        Self::ExpectedType { span }
    }

    pub fn too_many_arguments(span: SimpleSpan, expected: usize) -> Self {
        Self::TooManyArguments { span, expected }
    }

    pub fn missing_type_hint(span: SimpleSpan) -> Self {
        Self::MissingTypeHint { span }
    }

    pub fn constructor_not_in_family(
        ctx: &mut Ctx,
        span: SimpleSpan,
        ctr: &Symbol,
        fam: GlobalId
    ) -> Self {
        Self::ConstructorNotInFamily {
            span,
            ctr: ctx.resolve(ctr),
            fam: ctx.resolve_global(fam)
        }
    }

    pub fn expected_constructor(
        ctx: &mut Ctx,
        span: SimpleSpan,
        sym: &Symbol
    ) -> Self {
        Self::ExpectedConstructor { span, sym: ctx.resolve(sym) }
    }

    pub fn missing_family_constructor(
        ctx: &mut Ctx,
        span: SimpleSpan,
        ctr: GlobalId,
        fam: GlobalId
    ) -> Self {
        Self::MissingFamilyConstructor {
            span,
            ctr: ctx.resolve_global(ctr),
            fam: ctx.resolve_global(fam)
        }
    }

    pub fn duplicate_branch(span_first: SimpleSpan, span_duplicate: SimpleSpan) -> Self {
        Self::DuplicateBranch {
            span_first,
            span_duplicate
        }
    }

    pub fn invalid_branch_fields(span: SimpleSpan, expected: usize, got: usize) -> Self {
        Self::InvalidFieldsNum {
            span,
            expected,
            got
        }
    }

    pub fn wrong_annotation(ctx: &mut Ctx, span: SimpleSpan, expected: &Type<Expr>) -> Self {
        Self::WrongAnnotation { span, expected: expected.to_string(ctx) }
    }

    pub fn branch_impossible(ctx: &mut Ctx, ctr: GlobalId, span: SimpleSpan) -> Self {
        Self::BranchImpossible { name: ctx.resolve_global(ctr), span }
    }

    pub fn no_branch_body(ctx: &mut Ctx, ctr: GlobalId, span: SimpleSpan) -> Self {
        Self::MissingBranchBody { name: ctx.resolve_global(ctr), span }
    }

    pub fn cannot_unify(ctx: &mut Ctx, span: SimpleSpan, lhs: &Val, rhs: &Val, typ: &Val) -> Self {
        let lhs = lhs.read_back(ctx, typ).to_string(ctx);
        let rhs = rhs.read_back(ctx, typ).to_string(ctx);
        Self::CannotUnify { span, lhs, rhs }
    }

    pub fn unify_not_implemented(ctx: &mut Ctx, span: SimpleSpan, lhs: &Val, rhs: &Val, typ: &Val) -> Self {
        let lhs = lhs.read_back(ctx, typ).to_string(ctx);
        let rhs = rhs.read_back(ctx, typ).to_string(ctx);
        Self::UnifyNotImplemented { span, lhs, rhs }
    }

    pub fn non_strictly_positive(ctx: &mut Ctx, span: SimpleSpan, family: GlobalId) -> Self {
        Self::NonStrictlyPositive {
            span,
            family: ctx.resolve_global(family),
        }
    }

    pub fn do_escape(ctx: &mut Ctx, span: SimpleSpan, name: Option<Symbol>) -> Self {
        Self::DoEscape { 
            span, 
            name: if let Some(name) = name { ctx.resolve(&name) } else { "@0".to_string() }
        }
    }
}
