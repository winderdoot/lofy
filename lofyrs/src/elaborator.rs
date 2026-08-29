pub mod errors;

use std::collections::HashMap;
use std::hash::Hash;

use crate::elaborator::errors::SemanticError;
use crate::parser::ast::*;
use crate::common::{*, graph::*};
use crate::parser::ast::with_span;

use chumsky::span::{SimpleSpan, Spanned};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
/// Top level AST nodes
enum Definition<'a> {
    Let(&'a LetDecl),
    Fun(&'a FunDecl),
    Data(&'a DataDecl)
}

/// Top level symbol table used to find definition dependency order
struct SymbolTable<'a> {
    /* Raw symbol definitions from parser ast */
    definitions: HashMap<Symbol, Spanned<Definition<'a>>>,
    /* Symbol dependency graph */
    dependencies: Graph<Symbol>
}

impl<'a> SymbolTable<'a> {
    fn try_insert_symbol(table: &mut HashMap::<Symbol, Spanned<Definition>>, name: &Symbol, new_span: SimpleSpan, def: Spanned<Definition>) -> Vec<SemanticError> {
        let errors = vec![];

        /* Check for name collision */
        if let Some(previous) = table.get(name) {
            errors.push(SemanticError::NameCollision { symbol: name.clone(), first_use: previous.span, second_use: decl.span });
        }
        else {
            def.insert(name.inner, new_def);
        }

        errors
    }

    // Creates a symbol table. Does not check for advanced semantic errors.
    // Only checks for name collisions and undefined names.
    fn from_program(p: &Program) -> Result<Self, Vec<SemanticError>> {
        let mut data_decls = Vec::<Symbol>::new();
        let mut def_table = HashMap::<Symbol, Spanned<Definition>>::new();
        let mut dep = Graph::<Symbol>::new();
        let mut errors = vec![];

        for decl in &p.declarations {
            match &decl.inner {
                Decl::Data(data_decl) => {
                    let DataDecl { name, params, indices, makers } = &data_decl;
                    let new_def = with_span(Definition::Data(data_decl), &decl.span);

                    errors.push(
                        Self::try_insert_symbol(&mut def_table, &name.inner, decl.span, def_table)
                    )

                    /* TODO:
                       Go over params, indices and makers to mark all dependencies to top level structures.
                        */
                },
                Decl::Fun(fun_decl) => {
                    
                },
                Decl::Let(let_decl) => todo!(),
            }
        }

        /* Make sure that all dependencies that are mentioned actually exist in the definition map. Throw errors otherwise */

        /* Sort graph */

        todo!()
    }
}

/* Structure that holds all semantic/type information from analyzing lofy declarations.
   The language should support many passes that gather new definitions and can use
   previously defined symbols. */
pub struct ElaborationCtx {
    
}

impl Default for ElaborationCtx {
    fn default() -> Self {
        Self {  }
    }
}