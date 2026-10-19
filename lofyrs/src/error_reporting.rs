use ariadne::{ColorGenerator, Label, Report, ReportKind, Source};
use chumsky::span::{SimpleSpan};
use crate::elaborator::errors::{ElaborationError, SemanticError, TypeError};

// This struct unifies all errors for `report_error` function
pub enum LofyError {
    Semantic(SemanticError),
    Elaboration(ElaborationError),
    Group(Vec<Self>)
} 

impl LofyError {
    pub fn semantic(err: SemanticError) -> Self {
        Self::Semantic(err)
    }

    pub fn elaboration(err: ElaborationError) -> Self {
        Self::Elaboration(err)
    }

    pub fn group(errors: Vec<Self>) -> Self {
        Self::Group(errors)
    }
}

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
            LofyError::Semantic(err) => self.report_semantic(err),
            LofyError::Elaboration(err) => self.report_elaboration(err),
            LofyError::Group(lofy_errors) => {
                for err in lofy_errors {
                    self.report_error(err);
                }
            },
        }
    }

    fn report_semantic(&self, err: SemanticError) {
        let msg = err.to_string();
        match err {
            SemanticError::NameCollision { symbol: _, first_use, second_use } => {
                self.show_error(&msg, vec![first_use, second_use]);
            },
            SemanticError::UndefinedSymbol { symbol: _, use_at } => {
                self.show_error(&msg, vec![use_at]);
            },
            SemanticError::CyclicDependency { symbols: _, spans } => {
                self.show_error(&msg, spans.into_iter().map(Option::Some).collect());
            },
            SemanticError::BareEliminator { symbol, span } => todo!("Reporting error for 'BareEliminator' error not implemented yet"),
            SemanticError::InvalidEliminatorApp { symbol, num_args, found, span } => todo!("'InvalidEliminatorApp' error report not implemented yet"),
        }
    }

    fn report_elaboration(&self, err: ElaborationError) {
        let msg = err.to_string();
        match err {
            ElaborationError::Semantic(semantic_error) => self.report_semantic(semantic_error),
            ElaborationError::Type(type_error) => {
                match type_error {
                    TypeError::ExpectedExpr { span, expected, got } => todo!(),
                    TypeError::ExpectedStr { span, expected, got } => todo!(),
                    TypeError::DataMakerReturnTypeMissing { whole, type_constr, data_constr } => todo!(),
                }
            },
            ElaborationError::Value(value_error) => todo!(),
            ElaborationError::Library(lib_error) => todo!(),
            ElaborationError::Many(elaboration_errors) => {
                for err in elaboration_errors {
                    self.report_elaboration(err);
                }
            },
            ElaborationError::Custom(_, simple_span) => {
                self.show_error(&msg, vec![Some(simple_span)]);
            },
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
