use std::{collections::HashMap, io};

use ariadne::{ColorGenerator, Label, Report, ReportKind, Source};
use chumsky::{span::SimpleSpan};

use crate::errors::{lofy::LofyError, parsing::ParsingError, recursion::RecursionError, semantic::SemanticError, r#type::TypeError, value::ValueError};

pub struct ErrorReporter {
    sources: HashMap<String, Source<String>>,
}

impl ErrorReporter {
    pub fn from_sources(sources: &HashMap<String, String>) -> Self {
        let sources = sources
            .iter()
            .map(|(path, src)| (path.clone(), Source::from(src.clone())))
            .collect();
        
        Self { sources }
    }

    pub fn from_single(file_name: impl Into<String>, source: impl Into<String>) -> Self {
        let mut sources = HashMap::new();
        sources.insert(file_name.into(), Source::from(source.into()));
        Self { sources }
    }

    pub fn report_error(&self, err: LofyError, file_name: &str) {
        match err {
            LofyError::IO(error) => self.report_io(file_name, error),
            LofyError::InFile { path, err } => self.report_error(*err, &path),
            LofyError::Many(elaboration_errors) => {
                for err in elaboration_errors {
                    self.report_error(err, file_name);
                }
            },
            _ => {
                let spans = get_spans_from_err(&err);
                let msg = err.to_string();
                self.show_error(file_name, &msg, spans);
            }
        }
    }

    pub fn report_io(&self, file_name: &str, err: io::Error) {
        let msg = format!("IO error: {}", err);
        self.show_error(file_name, &msg, None);
    }

    fn show_error(&self, file_name: &str, err_msg: &str, spans: Option<Vec<SimpleSpan>>) {
        let mut colors = ColorGenerator::new();

        let Some(spans) = spans.filter(|s| !s.is_empty()) else {
            println!("{err_msg}");
            return;
        };

        let Some(source) = self.sources.get(file_name) else {
            println!("{file_name}: {err_msg}");
            return;
        };

        let start = spans.iter().map(|s| s.start).min().unwrap();
        let end = spans.iter().map(|s| s.end).max().unwrap();

        let mut report_builder =
            Report::build(ReportKind::Error, (file_name, start..end))
            .with_message(err_msg);

        let mut color;
        for span in spans {
            color = colors.next();
            report_builder = report_builder
                .with_label(Label::new((file_name, span.start .. span.end))
                    .with_message("Here")
                    .with_color(color)
                );
        }

        report_builder
            .finish()
            .print((file_name, source.clone()))
            .unwrap();
    }
}

fn get_spans_from_parsing(err: &ParsingError) -> Vec<SimpleSpan> {
    match err {
        ParsingError::Spanned { span, reason: _ } => vec![*span]
    }
}

fn get_spans_from_semantic(err: &SemanticError) -> Option<Vec<SimpleSpan>> {
    match err {
        SemanticError::NameCollision { symbol: _, first_use, second_use } => {
            let vec = [first_use, second_use].iter().filter_map(|x| **x).collect::<Vec<SimpleSpan>>();
            match vec.is_empty() {
                true => None,
                false => Some(vec),
            }
        },
        SemanticError::GlobalShadowing { symbol: _, shadowed_at } => shadowed_at.as_ref().map(|span| vec![*span]),
        SemanticError::UndefinedSymbol { symbol: _, use_at } => use_at.as_ref().map(|span| vec![*span]),
        SemanticError::CyclicDependency { cycle: _, spans } => Some(spans.clone())
    }
}

fn get_span_from_type(err: &TypeError) -> Vec<SimpleSpan> {
    match err {
        TypeError::DoEscape { span, .. }
        | TypeError::ExpectedExpr { span, .. }
        | TypeError::DataConstructorReturnTypeMissing { span, .. }
        | TypeError::ExpectedType { span, .. }
        | TypeError::TooManyArguments { span, .. }
        | TypeError::MissingTypeHint { span }
        | TypeError::ConstructorNotInFamily { span, .. }
        | TypeError::MissingFamilyConstructor { span, .. }
        | TypeError::ExpectedConstructor { span, .. }
        | TypeError::WrongAnnotation { span, .. }
        | TypeError::BranchImpossible { span, .. }
        | TypeError::MissingBranchBody { span, .. }
        | TypeError::CannotUnify { span, .. }
        | TypeError::UnifyNotImplemented { span, .. }
        | TypeError::NonStrictlyPositive { span, .. }
        | TypeError::InvalidFieldsNum { span, .. } => vec![*span],
        TypeError::DuplicateBranch { span_first, span_duplicate } => vec![*span_first, *span_duplicate],
    }
}

fn get_span_from_value(err: &ValueError) -> Vec<SimpleSpan> {
    match err {
        ValueError::ExpectedStr { span, .. }
        | ValueError::ExpectedFun { span, .. } => vec![*span],
    }
}

fn get_span_from_rec(err: &RecursionError) -> Vec<SimpleSpan> {
    match err {
        RecursionError::IterationLimit { span } 
        | RecursionError::VerificationFail { span } 
        | RecursionError::InvalidUse { span } => vec![*span],
    }
}

fn get_spans_from_err(err: &LofyError) -> Option<Vec<SimpleSpan>> {
    match err {
        LofyError::Parsing(parsing_error) => Some(get_spans_from_parsing(parsing_error)),
        LofyError::Semantic(semantic_error) => get_spans_from_semantic(semantic_error),
        LofyError::Type(type_error) => Some(get_span_from_type(type_error)),
        LofyError::Value(value_error) => Some(get_span_from_value(value_error)),
        LofyError::Module(_) => None,
        LofyError::Recursion(rec_error) => Some(get_span_from_rec(rec_error)),
        LofyError::BuiltinErr { .. } => None,
        _ => unreachable!("This error is not handled in 'get_spans_from_errs'"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elaborator::context::LofyBuiltin;
    use crate::errors::module::ModuleError;

    #[test]
    fn get_spans_from_err_extracts_expected_spans_for_each_variant() {
        let s1 = SimpleSpan::from(1..4);
        let s2 = SimpleSpan::from(8..12);

        assert_eq!(
            get_spans_from_err(&LofyError::Parsing(ParsingError::spanned(s1, "bad"))),
            Some(vec![s1])
        );
        assert_eq!(
            get_spans_from_err(&LofyError::Semantic(SemanticError::NameCollision {
                symbol: "x".into(),
                first_use: None,
                second_use: None,
            })),
            None
        );
        assert_eq!(
            get_spans_from_err(&LofyError::Semantic(SemanticError::NameCollision {
                symbol: "x".into(),
                first_use: Some(s1),
                second_use: Some(s2),
            })),
            Some(vec![s1, s2])
        );
        assert_eq!(
            get_spans_from_err(&LofyError::Semantic(SemanticError::GlobalShadowing {
                symbol: "Nat".into(),
                shadowed_at: Some(s1),
            })),
            Some(vec![s1])
        );
        assert_eq!(
            get_spans_from_err(&LofyError::Semantic(SemanticError::UndefinedSymbol {
                symbol: "u".into(),
                use_at: None,
            })),
            None
        );
        assert_eq!(
            get_spans_from_err(&LofyError::Semantic(SemanticError::CyclicDependency {
                cycle: "A -> A".into(),
                spans: vec![s1, s2],
            })),
            Some(vec![s1, s2])
        );
        assert_eq!(
            get_spans_from_err(&LofyError::Type(TypeError::duplicate_branch(s1, s2))),
            Some(vec![s1, s2])
        );
        assert_eq!(
            get_spans_from_err(&LofyError::Type(TypeError::expected_type(s1))),
            Some(vec![s1])
        );
        assert_eq!(
            get_spans_from_err(&LofyError::Value(ValueError::ExpectedFun {
                span: s1,
                found_typ: "Nat".into(),
            })),
            Some(vec![s1])
        );
        assert_eq!(
            get_spans_from_err(&LofyError::Recursion(RecursionError::verification_fail(s1))),
            Some(vec![s1])
        );
        assert_eq!(
            get_spans_from_err(&LofyError::Module(ModuleError::CyclicalDependency {
                file_cycle: vec!["a.lofy".into()],
            })),
            None
        );
        assert_eq!(
            get_spans_from_err(&LofyError::BuiltinErr {
                builtin: LofyBuiltin::VecFamily,
            }),
            None
        );
    }
}
