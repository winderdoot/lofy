use std::io;

use ariadne::{ColorGenerator, Label, Report, ReportKind, Source};
use chumsky::span::{SimpleSpan};
use crate::{elaborator::{context::Ctx, errors::{ErrorMessage, LofyError, SemanticError, TypeError, ValueError}}, parsing::errors::ParsingError};

pub struct ErrorReporter<'a> {
    file_name: &'a str,
    source: Source<&'a str>
}

impl<'a> ErrorReporter<'a> {
    pub fn new(file_name: &'a str, source: Source<&'a str>) -> Self {
        Self { file_name, source }
    }

    pub fn report_error(&self, err: LofyError, ctx: &mut Ctx) {
        match err {
            LofyError::IO(error) => self.report_io(error),
            LofyError::Parsing(parsing_error) => self.report_parsing(parsing_error, ctx),
            LofyError::Semantic(semantic_error) => self.report_semantic(semantic_error, ctx),
            LofyError::Type(type_error) => self.report_type(type_error, ctx),
            LofyError::Value(value_error) => self.report_value(value_error, ctx),
            LofyError::Many(elaboration_errors) => {
                for err in elaboration_errors {
                    self.report_error(err, ctx);
                }
            }
        }
    }

    pub fn report_io(&self, err: io::Error) {
        let msg = format!("IO error: {}", err);
        self.show_error(&msg, vec![]);
    }

    pub fn report_parsing(&self, err: ParsingError, ctx: &mut Ctx) {
        let msg = err.msg(ctx);
        match err {
            ParsingError::Spanned { span, reason: _ } => self.show_error(&msg, vec![Some(span)]),
        }
    }

    pub fn report_value(&self, err: ValueError, ctx: &mut Ctx) {
        let msg = err.msg(ctx);
        
        match err {
            //ValueError::ExpectedExpr { span, expected, got } => todo!(),
            ValueError::ExpectedStr { span, expected: _, got: _, names: _ } => self.show_error(&msg, vec![Some(span)]),
            //ValueError::DataMakerReturnTypeMissing { whole, type_constr, data_constr } => todo!(),
            ValueError::ExpectedFun { span, found_typ: _found, names: _ } => self.show_error(&msg, vec![Some(span)])
        }
    }

    pub fn report_type(&self, err: TypeError, ctx: &mut Ctx) {
        let msg = err.msg(ctx);
        
        // TODO: refactor this
        match err {
            TypeError::ExpectedExpr { span, expected: _, got: _, names: _ } => {
                self.show_error(&msg, vec![Some(span)])
            },
            TypeError::DataConstructorReturnTypeMissing { span, names: _ } => self.show_error(&msg, vec![Some(span)]),
            TypeError::ExpectedType { span, names: _ } => self.show_error(&msg, vec![Some(span)]),
            TypeError::TooManyArguments { span, expected: _ } => self.show_error(&msg, vec![Some(span)]),
            TypeError::MissingTypeHint { span } => self.show_error(&msg, vec![Some(span)]),
            TypeError::InvalidMatchTarget { span, names: _ } => self.show_error(&msg, vec![Some(span)]),
            TypeError::ConstructorNotInFamily { span, names: _, target_family: _ } => self.show_error(&msg, vec![Some(span)]),
            TypeError::DuplicateBranch { span_first, span_duplicate } => self.show_error(&msg, vec![Some(span_first), Some(span_duplicate)]),
            TypeError::InvalidArgsNum4Constructor { span, expected: _, got: _ } => self.show_error(&msg, vec![Some(span)]),
        }
    }

    fn report_semantic(&self, err: SemanticError, ctx: &mut Ctx) {
        let msg = err.msg(ctx);
        match err {
            SemanticError::NameCollision { symbol: _, first_use, second_use } => {
                self.show_error(&msg, vec![first_use, second_use]);
            },
            SemanticError::UndefinedSymbol { symbol: _, use_at } => {
                self.show_error(&msg, vec![use_at]);
            },
            SemanticError::CyclicDependency { symbols: _, spans } => {
                self.show_error(&msg, spans.into_iter().map(Option::Some).collect());
            }
        }
    }

    fn show_error(&self, err_msg: &str, spans: Vec<Option<SimpleSpan>>) {
        let mut colors = ColorGenerator::new();

        let Some(start) = spans.iter().map(|x| x.map(|s| s.start)).min().unwrap() else {
            return;
        };
        let Some(end) = spans.iter().map(|x| x.map(|s| s.end)).max().unwrap() else {
            return;
        };


        let mut report_builder = 
            Report::build(ReportKind::Error, (self.file_name, start..end))
            .with_message(err_msg);

        let mut color;
        for span in spans {
            color = colors.next();
            if let Some(span) = span {
                report_builder = report_builder
                    .with_label(Label::new((self.file_name, span.start .. span.end))
                                    .with_message("Here")
                                    .with_color(color)
                    );
            }
        }

        report_builder
            .finish()
            .print((self.file_name, self.source.clone()))
            .unwrap();
    }
}
