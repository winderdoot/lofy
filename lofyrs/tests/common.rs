use std::mem::discriminant;

use chumsky::span::SimpleSpan;
use lofyrs::errors::lofy::LofyError;

pub fn empty_span() -> SimpleSpan {
    SimpleSpan::from(0..0)
}

pub fn flatten_errors<'a>(err: &'a LofyError, out: &mut Vec<&'a LofyError>) {
    match err {
        LofyError::Many(errs) => {
            for e in errs {
                flatten_errors(e, out);
            }
        }
        LofyError::InFile { err, .. } => flatten_errors(err, out),
        other => out.push(other),
    }
}

pub fn same_error_variant(actual: &LofyError, expected: &LofyError) -> bool {
    match (actual, expected) {
        (LofyError::IO(a), LofyError::IO(b)) => a.kind() == b.kind(),
        (LofyError::Module(a), LofyError::Module(b)) => discriminant(a) == discriminant(b),
        (LofyError::Parsing(a), LofyError::Parsing(b)) => discriminant(a) == discriminant(b),
        (LofyError::Semantic(a), LofyError::Semantic(b)) => discriminant(a) == discriminant(b),
        (LofyError::Type(a), LofyError::Type(b)) => discriminant(a) == discriminant(b),
        (LofyError::Value(a), LofyError::Value(b)) => discriminant(a) == discriminant(b),
        (LofyError::Recursion(a), LofyError::Recursion(b)) => discriminant(a) == discriminant(b),
        (LofyError::BuiltinErr { .. }, LofyError::BuiltinErr { .. }) => true,
        _ => false,
    }
}

pub fn assert_error_variant(actual: LofyError, expected: impl Into<LofyError>) {
    let expected = expected.into();
    let mut errs = Vec::new();
    flatten_errors(&actual, &mut errs);
    assert!(
        !errs.is_empty() && errs.iter().all(|e| same_error_variant(e, &expected)),
        "Expected error variant {:?}, got: {:?}",
        expected,
        errs
    );
}
