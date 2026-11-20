use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use crate::elaborator::context::Ctx;
use crate::errors::lofy::LofyError;
use crate::errors::semantic::SemanticError;
use crate::parsing::ast::*;
use crate::common::{interner::Symbol, graph::*};


use chumsky::span::{SimpleSpan, Spanned};
use itertools::Itertools;

enum Action<'a> {
    PushLocal(Symbol),
    ProcessExpr(&'a RawExpr),
    TruncLocals(usize)
}

/// Helper struct used to find all symbols used in an expression.
struct SymbolCollector<'a> {
    symbols: HashSet<Symbol>,
    stack: Vec<Action<'a>>
}

impl<'a> SymbolCollector<'a> {
    fn process_let_expr(&mut self, bind: &'a LetDecl, exp: &'a RawExpr, locals: &mut [Symbol]) {
        self.stack.push(Action::TruncLocals(locals.len()));
        self.stack.push(Action::ProcessExpr(exp));

        let LetDecl { name, typ, def } = bind;
        self.stack.push(Action::PushLocal(name.inner));
        if let Some(typ) = typ {
            self.stack.push(Action::ProcessExpr(typ));
        }
        self.stack.push(Action::ProcessExpr(def));
    }

    fn process_match(&mut self, target: &'a RawExpr, branches: &'a [Spanned<MatchBranch>], locals: &mut [Symbol]) {
        branches
            .iter()
            .rev()
            .for_each(|b| {
                let MatchBranch { name, args, body } = &b.inner;
                /* Do not shadow constructor names with locals. Immediately mark dependency. */
                self.symbols.insert(name.inner);

                /* The rest happens in reverse order */
                self.stack.push(Action::TruncLocals(locals.len()));
                if let Some(e) = body {
                    self.stack.push(Action::ProcessExpr(e));
                }
                args
                    .iter()
                    .rev()
                    .for_each(|arg| {
                        if let Some(typ) = &arg.inner.typ {
                            self.stack.push(Action::ProcessExpr(&typ.inner))
                        }
                        self.stack.push(Action::PushLocal(arg.inner.name.inner))
                    });
            });
        self.stack.push(Action::ProcessExpr(target));
    }

    fn process_lambda(&mut self, args: &'a [Spanned<FullArg>], target: Option<&'a RawExpr>, body: &'a RawExpr, locals: &mut [Symbol]) {
        self.stack.push(Action::TruncLocals(locals.len()));
        self.stack.push(Action::ProcessExpr(body));
        if let Some(target) = target {
            self.stack.push(Action::ProcessExpr(target))
        }
        args
            .iter()
            .rev()
            .for_each(|arg| {
                self.stack.push(Action::ProcessExpr(&arg.typ));
                self.stack.push(Action::PushLocal(arg.name.inner));
            });
    }

    fn process_expr(&mut self, exp: &'a RawExpr, locals: &mut [Symbol]) {
        match exp {
            RawExpr::Universe(_) => {},
            RawExpr::Ident(symbol) => {
                if !locals.contains(symbol) {
                    self.symbols.insert(*symbol);
                }
            },
            RawExpr::Let { bind, exp } => {
                self.process_let_expr(bind, exp, locals);
            },
            RawExpr::Application { exp, args } => {
                args
                    .iter()
                    .rev()
                    .for_each(|arg| self.stack.push(Action::ProcessExpr(&arg.inner)));

                self.stack.push(Action::ProcessExpr(exp));
            },
            RawExpr::PiType { args, range: target } => {
                self.stack.push(Action::TruncLocals(locals.len()));
                self.stack.push(Action::ProcessExpr(target));
                args
                    .iter()
                    .rev()
                    .for_each(|arg| {
                        self.stack.push(Action::ProcessExpr(&arg.inner.typ));
                        if let Some(symbol) = arg.inner.name {
                            self.stack.push(Action::PushLocal(symbol.inner))
                        }
                    });
            },
            RawExpr::Match { target, branches } => self.process_match(target, branches, locals),
            RawExpr::Lambda { args, range: target, body } => {
                self.process_lambda(args, target.as_ref().map(|t| &t.inner), body, locals)
            }
            RawExpr::Pair { fst, snd } => {
                self.stack.push(Action::ProcessExpr(snd));
                self.stack.push(Action::ProcessExpr(fst));
            }
            RawExpr::Vec { items } => {
                for item in items {
                    self.stack.push(Action::ProcessExpr(item));
                }
            },
            RawExpr::List { items } =>  {
                for item in items {
                    self.stack.push(Action::ProcessExpr(item));
                }
            }
            RawExpr::Do { stmts, ret } => {
                self.stack.push(Action::TruncLocals(locals.len()));
                if let Some(ret) = ret {
                    self.stack.push(Action::ProcessExpr(ret));
                }
                for stmt in stmts.iter().rev() {
                    match &stmt.inner {
                        DoStmt::Bind { name, typ, expr } => {
                            self.stack.push(Action::PushLocal(name.inner));
                            if let Some(typ) = typ {
                                self.stack.push(Action::ProcessExpr(typ));
                            }
                            self.stack.push(Action::ProcessExpr(expr));
                        }
                        DoStmt::Let(LetDecl { name, typ, def }) => {
                            self.stack.push(Action::PushLocal(name.inner));
                            if let Some(typ) = typ {
                                self.stack.push(Action::ProcessExpr(typ));
                            }
                            self.stack.push(Action::ProcessExpr(def));
                        }
                        DoStmt::Action(expr) => {
                            self.stack.push(Action::ProcessExpr(expr));
                        }
                    }
                }
            }
            RawExpr::Print(e) => {
                self.stack.push(Action::ProcessExpr(e));
            }
        }
    }
}

/// Locals is unchanged by the time the function returns
pub fn collect_symbols(expr: &RawExpr, locals: &mut Vec<Symbol>) -> Vec<Symbol> {
    let mut collector = SymbolCollector { symbols: HashSet::new(), stack: Vec::new() };

    collector.stack.push(Action::ProcessExpr(expr));

    while let Some(exp) = collector.stack.pop() {
        match exp {
            Action::PushLocal(symbol) => locals.push(symbol),
            Action::ProcessExpr(exp) => collector.process_expr(exp, locals),
            Action::TruncLocals(new_size) => locals.truncate(new_size),
        }
    }

    /* TODO: Change this so that the return type is HashSet */   
    collector
        .symbols
        .into_iter()
        .collect()
}

#[cfg(test)]
mod test_collection {
    use crate::{elaborator::{context::Ctx, symbol_order::collect_symbols}, parsing::ast::{RawAst, RawItem}};

    #[test]
    fn symbol_collector_from_expr() {
        let input = "match add1(0) {
            Zero => {
                let x : Natty = global((add2(2), some_sym));
                z * x + 2
            },
            Succ(n: Type) => Fun(y: Nat, Vec(n, y))
        }";
        let mut ctx = Ctx::default();
        let ast = RawAst::from_source(input, &mut ctx).expect("Expected Ok");

        let RawItem::Expr(expr) = &ast.items[0].inner else {
            panic!();
        };
        let mut locals = vec![];
        let symbols = 
            collect_symbols(&expr, &mut locals)
            .into_iter()
            .map(|s| ctx.resolve(&s))
            .collect::<Vec<_>>();

        let expected = vec!["Succ", "Zero", "add1", "global", "add2", "some_sym", "Natty", "z", "Nat", "Vec", "Z", "S", "add", "mul"];
        assert_eq!(symbols.len(), expected.len());
        
        expected
            .into_iter()
            .for_each(|s| {
                assert!(symbols.contains(&s.to_string()))
            })
    }

    #[test]
    fn symbol_collector_from_do_and_print() {
        let input = "do {
            let x : Option(Nat) <- read(global_ty);
            let y = helper(x);
            print!(y);
            final_fn(x, y)
        }";
        let mut ctx = Ctx::default();
        let ast = RawAst::from_source(input, &mut ctx).expect("Expected Ok");

        let RawItem::Expr(expr) = &ast.items[0].inner else {
            panic!();
        };
        let mut locals = vec![];
        let symbols = collect_symbols(expr, &mut locals)
            .into_iter()
            .map(|s| ctx.resolve(&s))
            .collect::<Vec<_>>();

        assert!(locals.is_empty());
        let expected = vec!["Option", "Nat", "read", "global_ty", "helper", "final_fn"];
        assert_eq!(symbols.len(), expected.len());
        for s in expected {
            assert!(symbols.contains(&s.to_string()), "Missing symbol {s}");
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
/// Top level AST nodes
pub enum Definition<'a> {
    Let(&'a LetDecl),
    Fun(&'a FunDecl),
    Data(&'a DataDecl)
}

/// Top level symbol table used to find definition dependency order
pub struct SymbolTable<'a> {
    /* Raw symbol definitions from parser ast */
    pub definitions: HashMap<Symbol, Spanned<Definition<'a>>>,
    /* Reversed topological order of symbol dependencies.
       Symbols should be analyzed in this order. */
    pub order: Vec<Symbol>,
    /* List of expressions to be evaluated after all definitions are checked */
    pub expressions: Vec<Spanned<&'a RawExpr>>,
    /* Set of recursive functions */
    pub recursive: HashSet<Symbol>,
    /* List of imported file paths */
    pub imports: Vec<Spanned<String>>
}

/// Helper struct that holds all context used while building the raw symbol table
struct SymbolTableCtx<'a, 'b> {
    def_table: HashMap<Symbol, Spanned<Definition<'a>>>,
    graph: Graph<Symbol>,
    locals: Vec<Symbol>,
    errors: Vec<SemanticError>,
    recursive: HashSet<Symbol>,
    ctx: &'b mut Ctx
}

impl<'a, 'b> SymbolTableCtx<'a, 'b> {
    fn new(ctx: &'b mut Ctx) -> Self {
        Self {
            def_table: HashMap::<Symbol, Spanned<Definition>>::new(),
            graph: Graph::<Symbol>::new(),
            locals: Vec::<Symbol>::new(),
            errors: vec![],
            recursive: HashSet::default(),
            ctx
        }
    }

    fn try_insert_unique(&mut self, name: &Symbol, def: Spanned<Definition<'a>>) {
        /* Check for name collision or global data type/constructor shadowing */
        let Some(previous) = self.def_table.get(name) else {
            self.def_table.insert(*name, def);
            self.graph.add_vertex(*name);
            return;
        };

        if let Definition::Data(_) = &previous.inner {
            self.errors.push(SemanticError::global_shadowing(
                self.ctx,
                name,
                Some(def.span)
            ));
        }
        else if let Definition::Data(_) = &def.inner {
            self.errors.push(SemanticError::global_shadowing(
                self.ctx,
                name,
                Some(previous.span)
            ));
        }
        else {
            self.errors.push(SemanticError::name_collision(
                self.ctx,
                name,
                Some(previous.span),
                Some(def.span)
            ));
        }
        
        /* Also mark this symbol as a vertex in the graph */
        self.graph.add_vertex(*name);
    }

    fn process_data_decl(&mut self, decl: &'a DataDecl, span: SimpleSpan) {
        let DataDecl { name, params, indices, makers } = decl;
        let new_def = with_span(Definition::Data(decl), &span);

        self.try_insert_unique(&name.inner, new_def);

        let mut dependencies = vec![];

        let prev_locals = self.locals.len();
        params
            .iter()
            .map(|p| &p.inner)
            .for_each(|p| {
                self.locals.push(p.name.inner);
                dependencies.append(&mut collect_symbols(&p.typ.inner, &mut self.locals));
            });
        indices
            .iter()
            .map(|i| &i.inner)
            .for_each(|i| {
                dependencies.append(&mut collect_symbols(i, &mut self.locals));
            });
        makers
            .iter()
            .for_each(|spanned_m| {
                let m = &spanned_m.inner;
                self.try_insert_unique(&m.name.inner, with_span(Definition::Data(decl), &span));
                let prev_locals = self.locals.len();
                let DataMaker { name: _, args, range: target } = m;
                args
                    .iter()
                    .map(|a| &a.inner)
                    .for_each(|a| {
                        if let Some(name) = a.name {
                            self.locals.push(name.inner);
                        }
                        dependencies.append(&mut collect_symbols(&a.typ.inner, &mut self.locals));
                    });
                /* The returned type from the maker could technically contain new symbols.
                    Even if it's generally foolish. */
                if let Some(target) = target {
                    dependencies.append(&mut collect_symbols(target, &mut self.locals));
                }

                self.locals.truncate(prev_locals);
            });
        self.locals.truncate(prev_locals);
        
        /* Types are allowed to refer to themselves. Do not treat it as a cycle */
        dependencies.retain(|s| *s != name.inner);
        dependencies
            .iter()
            .dedup()
            .for_each(|s| {
                self.graph.add_edge(name.inner, *s);
            });
    }

    fn process_fun_decl(&mut self, decl: &'a FunDecl, span: SimpleSpan) {
        let FunDecl { name, args, range: target, body } = decl;
        let new_def = with_span(Definition::Fun(decl), &span);

        self.try_insert_unique(name, new_def);

        let mut dependencies = vec![];
        let prev_locals = self.locals.len();

        args
            .iter()
            .map(|a| &a.inner)
            .for_each(|a| {
                self.locals.push(a.name.inner);
                dependencies.append(&mut collect_symbols(&a.typ.inner, &mut self.locals));
            });
        
        dependencies.append(&mut collect_symbols(&target.inner, &mut self.locals));
        dependencies.append(&mut collect_symbols(body, &mut self.locals));

        self.locals.truncate(prev_locals);

        /* Functions are allowed to refer to themselves. Do not treat it as a cycle.
         * Mark the recursive nature of the function for later use. */
        if dependencies.contains(&name.inner) {
            self.recursive.insert(name.inner);
        }
        dependencies.retain(|s| *s != name.inner);
        dependencies
            .iter()
            .dedup()
            .for_each(|s| {
                self.graph.add_edge(name.inner, *s);
            });
    }

    fn process_let_decl(&mut self, decl: &'a LetDecl, span: SimpleSpan) {
        let LetDecl { name, typ, def } = decl;
        let new_def = with_span(Definition::Let(decl), &span);

        let mut dependencies = vec![];
        let prev_locals = self.locals.len();

        /* First collect dependencies */
        if let Some(typ) = typ {
            dependencies.append(&mut collect_symbols(&typ.inner, &mut self.locals));
        }
        dependencies.append(&mut collect_symbols(&def.inner, &mut self.locals));

        /* Top level let declarations cannot shadow other symbols. */
        self.try_insert_unique(&name.inner, new_def);

        self.locals.truncate(prev_locals);

        /* If global let references itself we will get an error while sorting graph. */
        dependencies
            .iter()
            .dedup()
            .for_each(|s| {
                self.graph.add_edge(name.inner, *s);
            });
    }

    fn connect_data_makers(&mut self) {
        /* Go through all defined data types and connect their vertices to their makers. */
        self.def_table
            .iter()
            .filter_map(|(sym, def)| {
                match def.inner {
                    Definition::Data(data_decl) if *sym == data_decl.name.inner => Some((sym, data_decl)),
                    _ => None
                }
            })
            .for_each(|(sym, decl)| {
                let DataDecl { name: _, params: _, indices: _, makers } = decl;
                makers
                    .iter()
                    .map(|m| &m.inner)
                    .for_each(|m| {
                        if sym != &m.name.inner {
                            self.graph.merge_vertices(sym, &m.name.inner);
                        }
                    });
            });
    }
}

impl<'a, 'b> SymbolTable<'a> {   
    // Creates a symbol table. Does not check for advanced semantic errors.
    // Only checks for name collisions and undefined names.
    pub fn from_program(p: &'a RawAst, ctx: &'b mut Ctx) -> Result<Self, LofyError> {
        let mut ctx = SymbolTableCtx::new(ctx);
        let mut order = Vec::<Symbol>::new();
        let mut expressions = Vec::<Spanned<&RawExpr>>::new();
        let mut imports = Vec::<Spanned<String>>::new();

        p.items
            .iter()
            .map(|d| (&d.inner, d.span))
            .for_each(|(decl, span)| {
                match decl {
                    RawItem::Data(data_decl) => ctx.process_data_decl(data_decl, span),
                    RawItem::Fun(fun_decl) => ctx.process_fun_decl(fun_decl, span),
                    RawItem::Let(let_decl) => ctx.process_let_decl(let_decl, span),
                    RawItem::Expr(expr) => expressions.push(Spanned { inner: expr, span }),
                    RawItem::Import(path) => imports.push(path.clone()),
                }
            });

        ctx.connect_data_makers();
        match ctx.graph.sort_topologically() {
            Ok(out) => order = out.into_iter().rev().collect::<Vec<_>>(),
            Err(cycle) => {
                let spans = cycle
                    .iter()
                    .map(|sym| ctx.def_table[sym].span)
                    .collect::<Vec<_>>();

                ctx.errors.push(SemanticError::cyclic_dependency(ctx.ctx, &cycle, spans));
            },
        }

        if !ctx.errors.is_empty() {
            let errs = ctx
                .errors
                .into_iter()
                .map(LofyError::Semantic)
                .collect::<Vec<_>>();

            Err(LofyError::Many(errs))
        }
        else {
            Ok(SymbolTable {
                definitions: ctx.def_table,
                order,
                expressions,
                recursive: ctx.recursive,
                imports
            })
        }
    }
}

#[cfg(test)]
mod test_symbol_table {
    use super::*;
    use crate::{elaborator::context::Ctx};

    #[test]
    fn symbol_table_from_program_order_contains_all_top_levels() {
        let input = "
        data Bool { true, false }
        data Nat {
            Z,
            S(n: Nat)
        }
        let ZERO = Z;
        let zero = 0;
        let one = S(ZERO);
        fun add(n: Nat, m: Nat) -> Nat {
            match n {
                Z => m,
                S(n) => S(add(n, m))
            }
        }
        data List(E: Type) {
            nil,
            cons(e: E, es: List(E)) -> List(E)
        }
        let test_list = cons(Nat, 1, cons(Nat, 2, cons(Nat, 3, nil)));
        fun llen(E: Type, l: List(E)) -> Nat {
            match l {
                nil => ZERO,
                cons(E: Type, e: E, es: List(E)) => {
                    add(llen(E, es), 1)
                }
            }
        }
        let main = llen(Nat, test_list);
        main
        ";
        let mut ctx = Ctx::default();
        let ast = RawAst::from_source(input, &mut ctx).expect("Expected Ok");
        let Ok(table) = SymbolTable::from_program(&ast, &mut ctx) else {
            panic!();
        };

        let ordered_syms = table.order
            .into_iter()
            .map(|s| ctx.resolve(&s))
            .collect::<Vec<_>>();

        let syms = ["Bool", "Nat", "ZERO", "zero", "one", "add", "List", "test_list", "llen", "main"];
        syms
            .iter()
            .for_each(|s| {
                assert!(ordered_syms.contains(&s.to_string()))
            });
    }

    #[test]
    fn collect_symbols_respects_scoping_and_always_collects_match_constructors() {
        let input = "
        |Ctor: Type, x: GlobalDom| -> GlobalRet {
            let y: LetTyp = x;
            let f: Fun(z: PiDom, z) = |w: LamDom| { w };
            match y {
                Ctor(field: FieldTyp) => field
            }
        }
        ";
        let mut ctx = Ctx::default();
        let ast = RawAst::from_source(input, &mut ctx).unwrap();
        let RawItem::Expr(expr) = &ast.items[0].inner else {
            panic!("expected expr");
        };
        let mut locals = vec![];
        let symbols: HashSet<String> = collect_symbols(expr, &mut locals)
            .into_iter()
            .map(|s| ctx.resolve(&s))
            .collect();

        assert!(locals.is_empty(), "locals stack must be restored");
        for expected in ["GlobalDom", "GlobalRet", "LetTyp", "PiDom", "LamDom", "FieldTyp", "Ctor"] {
            assert!(symbols.contains(expected), "missing expected symbol {expected} in {symbols:?}");
        }
        for bound in ["x", "y", "f", "z", "w", "field"] {
            assert!(!symbols.contains(bound), "bound local {bound} should not be collected");
        }
    }

    #[test]
    fn symbol_table_topological_order_and_recursive_detection() {
        let input = "
        let two = S(one);
        fun double(n: Nat) -> Nat {
            match n { Z => Z, S(k) => S(S(double(k))) }
        }
        fun id_nat(n: Nat) -> Nat { n }
        let one = S(Z);
        data Nat { Z, S(n: Nat) }
        ";
        let mut ctx = Ctx::default();
        let ast = RawAst::from_source(input, &mut ctx).unwrap();
        let table = SymbolTable::from_program(&ast, &mut ctx).unwrap();

        let mut pos = |name: &str| {
            let sym = ctx.interner.get_or_intern(name);
            table.order.iter().position(|s| *s == sym).unwrap()
        };

        let nat_pos = pos("Nat");
        let one_pos = pos("one");
        let two_pos = pos("two");
        let double_pos = pos("double");
        let id_nat_pos = pos("id_nat");
        assert!(nat_pos < one_pos);
        assert!(one_pos < two_pos);
        assert!(nat_pos < double_pos);
        assert!(nat_pos < id_nat_pos);

        let double_sym = ctx.interner.get_or_intern("double");
        let id_nat_sym = ctx.interner.get_or_intern("id_nat");
        assert!(table.recursive.contains(&double_sym));
        assert!(!table.recursive.contains(&id_nat_sym));
    }

    #[test]
    fn symbol_table_reports_collisions_shadowing_and_cycles() {
        // NameCollision between two lets
        let mut ctx = Ctx::default();
        let ast = RawAst::from_source("let a = Type; let a = Type;", &mut ctx).unwrap();
        let err = SymbolTable::from_program(&ast, &mut ctx).err().unwrap();
        assert!(matches!(
            err,
            LofyError::Many(ref errs)
                if errs.iter().any(|e| matches!(e, LofyError::Semantic(SemanticError::NameCollision { symbol, .. }) if symbol == "a"))
        ));

        // GlobalShadowing between let and data constructor
        let mut ctx = Ctx::default();
        let ast = RawAst::from_source("data Foo { bar } let bar = Type;", &mut ctx).unwrap();
        let err = SymbolTable::from_program(&ast, &mut ctx).err().unwrap();
        assert!(matches!(
            err,
            LofyError::Many(ref errs)
                if errs.iter().any(|e| matches!(e, LofyError::Semantic(SemanticError::GlobalShadowing { symbol, .. }) if symbol == "bar"))
        ));

        // CyclicDependency for self-referencing let, mutual fun, and mutual data
        for prog in [
            "let x = x;",
            "fun f(n: Type) -> Type { g(n) } fun g(n: Type) -> Type { f(n) }",
            "data A { a(B) } data B { b(A) }",
        ] {
            let mut ctx = Ctx::default();
            let ast = RawAst::from_source(prog, &mut ctx).unwrap();
            let err = SymbolTable::from_program(&ast, &mut ctx).err().unwrap();
            assert!(
                matches!(
                    err,
                    LofyError::Many(ref errs)
                        if errs.iter().any(|e| matches!(e, LofyError::Semantic(SemanticError::CyclicDependency { .. })))
                ),
                "expected CyclicDependency for `{prog}`, got {err:?}"
            );
        }
    }
}