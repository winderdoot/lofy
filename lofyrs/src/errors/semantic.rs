use chumsky::span::SimpleSpan;
use thiserror::Error;

use crate::errors::reporter::ErrorMessage;

#[derive(Error, Debug, Clone)]
pub enum SemanticError {
    #[error("Symbol '{symbol}' already defined")]
    NameCollision {
        symbol: String,
        first_use: Option<SimpleSpan>,
        second_use: Option<SimpleSpan>
    },
    #[error("Symbol '{symbol}' is not defined")]
    UndefinedSymbol {
        symbol: String,
        use_at: Option<SimpleSpan>
    },
    #[error("Found cyclic dependency in symbol definitions")]
    CyclicDependency {
        symbols: Vec<String>,
        spans: Vec<SimpleSpan>
    }
}

impl ErrorMessage for SemanticError {
    fn msg(&self) -> String {
        let mut msg = "Semantic error: ".to_string();
        
        let postfix = match self {
            SemanticError::CyclicDependency { symbols, spans: _ } => {
                let mut msg = "Cyclic dependency found:\n".to_string();
                for s in symbols {
                    msg.push_str(" -> ");
                    msg.push_str(s);
                }
                msg.push_str(&symbols[0]);

                msg
            },
            _ => self.to_string()
        };

        msg.push_str(&postfix);
        
        msg
    }
}