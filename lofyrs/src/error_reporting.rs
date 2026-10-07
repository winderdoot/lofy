use ariadne::{ColorGenerator, Label, Report, ReportKind, Source};
use chumsky::span::{SimpleSpan};
use crate::{elaborator::errors::SemanticError};

// This struct unifies all errors for `report_error` function
pub enum LofyError {
    SemanticError(SemanticError)
} 

impl LofyError {
    fn semantic_error(err: SemanticError) -> Self {
        Self::SemanticError(err)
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
            LofyError::SemanticError(semantic_error) => self.report_semantic_err(semantic_error),
        }
    }

    fn report_semantic_err(&self, err: SemanticError) {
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
            SemanticError::BareEliminator { symbol, span } => todo!(),
            SemanticError::InvalidEliminatorApp { symbol, num_args, found, span } => todo!(),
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
