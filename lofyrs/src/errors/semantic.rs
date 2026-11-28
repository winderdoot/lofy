use chumsky::span::SimpleSpan;
use thiserror::Error;

use crate::{common::interner::Symbol, elaborator::context::Ctx};

#[derive(Error, Debug, Clone)]
pub enum SemanticError {
    #[error("Symbol '{symbol}' already defined")]
    NameCollision {
        symbol: String,
        first_use: Option<SimpleSpan>,
        second_use: Option<SimpleSpan>
    },
    #[error("Cannot shadow data type or constructor '{symbol}'")]
    GlobalShadowing {
        symbol: String,
        shadowed_at: Option<SimpleSpan>
    },
    #[error("Symbol '{symbol}' is not defined")]
    UndefinedSymbol {
        symbol: String,
        use_at: Option<SimpleSpan>
    },
    #[error("Cyclic dependency found:\n{cycle}")]
    CyclicDependency {
        cycle: String,
        spans: Vec<SimpleSpan>
    }
}

impl SemanticError {
    pub fn name_collision(
        ctx: &mut Ctx,
        symbol: &Symbol,
        first_use: Option<SimpleSpan>,
        second_use: Option<SimpleSpan>
    ) -> Self {
        Self::NameCollision {
            symbol: ctx.resolve(symbol),
            first_use,
            second_use,
        }
    }

    pub fn global_shadowing(
        ctx: &mut Ctx,
        symbol: &Symbol,
        shadowed_at: Option<SimpleSpan>
    ) -> Self {
        Self::GlobalShadowing {
            symbol: ctx.resolve(symbol),
            shadowed_at,
        }
    }

    pub fn undefined_symbol(
        ctx: &mut Ctx,
        symbol: &Symbol,
        use_at: Option<SimpleSpan>
    ) -> Self {
        Self::UndefinedSymbol {
            symbol: ctx.resolve(symbol),
            use_at,
        }
    }

    pub fn cyclic_dependency(
        ctx: &mut Ctx,
        symbols: &[Symbol],
        spans: Vec<SimpleSpan>
    ) -> Self {
        let resolved = symbols
            .iter()
            .map(|s| ctx.resolve(s))
            .collect::<Vec<_>>();

        let mut cycle = String::new();
        for s in &resolved {
            cycle.push_str(" -> ");
            cycle.push_str(s);
        }
        if let Some(first) = resolved.first() {
            cycle.push_str(first);
        }

        Self::CyclicDependency { cycle, spans }
    }
}
