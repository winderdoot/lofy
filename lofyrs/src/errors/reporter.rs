use std::io;

use ariadne::{ColorGenerator, Label, Report, ReportKind, Source};
use chumsky::{span::SimpleSpan};

use crate::errors::{lofy::LofyError, parsing::ParsingError, semantic::SemanticError, r#type::TypeError, value::ValueError};

pub struct ErrorReporter<'a> {
    file_name: &'a str,
    source: Source<&'a str>
}

impl<'a> ErrorReporter<'a> {
    pub fn new(file_name: &'a str, source: Source<&'a str>) -> Self {
        Self { file_name, source }
    }

    pub fn report_error(&self, err: LofyError) {
        match err {
            LofyError::IO(error) => self.report_io(error),
            LofyError::Many(elaboration_errors) => {
                for err in elaboration_errors {
                    self.report_error(err);
                }
            },
            _ => {
                let spans = get_spans_from_err(&err);
                let msg = err.to_string();
                self.show_error(&msg, spans);
            }
        }
    }

    pub fn report_io(&self, err: io::Error) {
        let msg = format!("IO error: {}", err);
        self.show_error(&msg, None);
    }

    fn show_error(&self, err_msg: &str, spans: Option<Vec<SimpleSpan>>) {
        let mut colors = ColorGenerator::new();

        if spans.is_none() {
            println!("{err_msg}");
            return;
        }

        let spans = spans.unwrap();
        let start = spans.iter().map(|s| s.start).min().unwrap();
        let end = spans.iter().map(|s| s.end).max().unwrap();


        let mut report_builder = 
            Report::build(ReportKind::Error, (self.file_name, start..end))
            .with_message(err_msg);

        let mut color;
        for span in spans {
            color = colors.next();
            report_builder = report_builder
                .with_label(Label::new((self.file_name, span.start .. span.end))
                    .with_message("Here")
                    .with_color(color)
                );
        }

        report_builder
            .finish()
            .print((self.file_name, self.source.clone()))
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
            let vec = vec![first_use, second_use].iter().filter_map(|x| **x).collect::<Vec<SimpleSpan>>();
            match vec.is_empty() {
                true => None,
                false => Some(vec),
            }
        },
        SemanticError::UndefinedSymbol { symbol: _, use_at } => match use_at {
            Some(span) => Some(vec![*span]),
            None => None,
        },
        SemanticError::CyclicDependency { cycle: _, spans } => Some(spans.clone())
    }
}

fn get_span_from_type(err: &TypeError) -> Vec<SimpleSpan> {
    match err {
        TypeError::ExpectedExpr { span, .. }
        | TypeError::DataConstructorReturnTypeMissing { span, .. }
        | TypeError::ExpectedType { span, .. }
        | TypeError::TooManyArguments { span, .. }
        | TypeError::MissingTypeHint { span }
        | TypeError::InvalidMatchTarget { span, .. }
        | TypeError::ConstructorNotInFamily { span, .. }
        | TypeError::MissingFamilyConstructor { span, .. }
        | TypeError::ExpectedConstructor { span, .. }
        | TypeError::WrongAnnotation { span, .. }
        | TypeError::BranchImpossible { span, .. }
        | TypeError::MissingBranchBody { span, .. }
        | TypeError::CannotUnify { span, .. }
        | TypeError::UnifyNotImplemented { span, .. }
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

fn get_spans_from_err(err: &LofyError) -> Option<Vec<SimpleSpan>> {
    match err {
        LofyError::Parsing(parsing_error) => Some(get_spans_from_parsing(parsing_error)),
        LofyError::Semantic(semantic_error) => get_spans_from_semantic(semantic_error),
        LofyError::Type(type_error) => Some(get_span_from_type(type_error)),
        LofyError::Value(value_error) => Some(get_span_from_value(value_error)),
        _ => unreachable!("This error is not handled in 'get_spans_from_errs'"),
    }
}