#![doc = include_str!("../../docs/context.md")]

use std::collections::HashMap;
use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};
use crate::common::interner::*;
use crate::elaborator::data_types::{GlobalId, Globals};
use crate::elaborator::evaluation::eval::Eval;
use crate::elaborator::evaluation::neut::{Neut, NeutKind, NeutMaker};
use crate::elaborator::io::io_handler::{IoHandler, StdIoHandler};
use crate::elaborator::read_back::{ReadBackType, ReadBackVal};
use crate::elaborator::recursion::collector::MatrixCollector;
use crate::errors::lofy::LofyError;
use crate::errors::semantic::SemanticError;
use crate::parsing::{ast::*};
use crate::elaborator::evaluation::{value::*};
use crate::lofy_modules::module_loader::ModuleLoader;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum LofyBuiltin {
    PairFamily,
    PairConstructor,
    VecFamily,
    Vnil,
    Vcons,
    ListFamily,
    Nil,
    Cons,
    Succ,
    Zero,
    NatFamily,
    UnitFamily,
    UnitConstructor,
    OptionFamily,
    NoneConstructor,
    SomeConstructor,
    IoFamily,
    IoPure,
    IoBind,
    IoPrint,
    IoRead,
}

impl LofyBuiltin {
    pub const ALL: [LofyBuiltin; 21] = [
        LofyBuiltin::PairFamily,
        LofyBuiltin::PairConstructor,
        LofyBuiltin::VecFamily,
        LofyBuiltin::Vnil,
        LofyBuiltin::Vcons,
        LofyBuiltin::ListFamily,
        LofyBuiltin::Nil,
        LofyBuiltin::Cons,
        LofyBuiltin::Succ,
        LofyBuiltin::Zero,
        LofyBuiltin::NatFamily,
        LofyBuiltin::UnitFamily,
        LofyBuiltin::UnitConstructor,
        LofyBuiltin::OptionFamily,
        LofyBuiltin::NoneConstructor,
        LofyBuiltin::SomeConstructor,
        LofyBuiltin::IoFamily,
        LofyBuiltin::IoPure,
        LofyBuiltin::IoBind,
        LofyBuiltin::IoPrint,
        LofyBuiltin::IoRead,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            LofyBuiltin::PairFamily => "Pair",
            LofyBuiltin::PairConstructor => "pair",
            LofyBuiltin::VecFamily => "Vec",
            LofyBuiltin::Vnil => "vnil",
            LofyBuiltin::Vcons => "vcons",
            LofyBuiltin::ListFamily => "List",
            LofyBuiltin::Nil => "nil",
            LofyBuiltin::Cons => "cons",
            LofyBuiltin::Succ => SUCC,
            LofyBuiltin::Zero => ZERO,
            LofyBuiltin::NatFamily => "Nat",
            LofyBuiltin::UnitFamily => "Unit",
            LofyBuiltin::UnitConstructor => "unit",
            LofyBuiltin::OptionFamily => "Option",
            LofyBuiltin::NoneConstructor => "none",
            LofyBuiltin::SomeConstructor => "some",
            LofyBuiltin::IoFamily => "IO",
            LofyBuiltin::IoPure => "pure",
            LofyBuiltin::IoBind => "bind",
            LofyBuiltin::IoPrint => "print",
            LofyBuiltin::IoRead => "read",
        }
    }
}

impl std::fmt::Display for LofyBuiltin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SymInfo {
    stack_depth: usize,
    defined_at: SimpleSpan
}

/// Structure that contains information on the definitions and types of all encountered symbols.
/// For each introduced symbol x it will hold it's definition (for example the lambda expression that is represented by a function name)
/// and it's type (Fun(X, Y)).
/// Used to translate symbols to De Brujin indices.
/// See [De Brujin Indices](self) for details.
pub struct Ctx {
    /// Stack of definitons of symbols that were introduced
    defs: Vec<Val>,
    /// Stack of types of symbols that were introduced
    types: Vec<Val>,
    /// Stack of symbols, used to lookup the 'name' associated with
    /// a de Brujin index
    names: Vec<Symbol>,
    /// Counter that is incremented each time a fresh symbol is generated
    used_fresh: usize,
    /// A vector of scopes. Each scope is a map: Symbol -> SymInfo
    maps: Vec<HashMap<Symbol, SymInfo>>,
    builtin_to_sym: HashMap<LofyBuiltin, Symbol>,
    /// Stored information about global symbols
    pub globals: Globals,
    /// Interner
    pub interner: Interner,
    /// Tracks loaded modules
    pub module_loader: ModuleLoader,
    pub collector: Option<MatrixCollector>,
    pub io_handler: Box<dyn IoHandler>
}

impl Default for Ctx {
    fn default() -> Self {
        let mut ctx = Self { 
            defs: Default::default(), 
            types: Default::default(),
            names: Default::default(),
            maps: vec![HashMap::default()],
            globals: Default::default(),
            builtin_to_sym: Default::default(), 
            interner: Interner::default(),
            used_fresh: 0,
            module_loader: ModuleLoader::default(),
            collector: None,
            io_handler: Box::new(StdIoHandler {})
        };

        ctx.insert_builtins();

        ctx
    }
}

/// Basic context operations and translating De Brujin indices
impl Ctx {
    pub fn with_io_handler(io: Box<dyn IoHandler>) -> Self {
        let ctx = Ctx::default();
        Self { io_handler: io, ..ctx }
    }

    fn insert_builtins(&mut self) {
        for builtin in LofyBuiltin::ALL {
            let sym = self.interner.get_or_intern(builtin.name());
            self.builtin_to_sym.insert(builtin, sym);
        }
    }

    /// Looks up a builtin symbol and resolves it to a De Bruijn index in the context.
    pub fn builtin_to_ind(&self, builtin: LofyBuiltin) -> Result<usize, LofyError> {
        let sym = self.builtin_to_sym[&builtin];
        self.sym_to_ind(sym)
            .ok_or(LofyError::BuiltinErr { builtin })
    }

    /// Looks up a builtin symbol and resolves it to its registered `GlobalId`.
    pub fn builtin_to_global(&self, builtin: LofyBuiltin) -> Result<GlobalId, LofyError> {
        let sym = self.builtin_to_sym[&builtin];
        self.globals
            .sym_to_global
            .get(&sym)
            .copied()
            .ok_or(LofyError::BuiltinErr { builtin })
    }

    pub fn current_level(&self) -> usize {
        self.defs.len()
    }

    /// Enter a new scope, calculate `f` and then exit the scope.
    /// If f fails, this guarantees that the context is clean afterwards.
    pub fn with_scope<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> T
    ) -> T {
        /* Enter scope */
        self.maps.push(HashMap::new());
        let saved_globals = self.globals.len();
        
        let res = f(self);
    
        /* Try to exit scope. 
         * If we're in global scope, do nothing */ 
        if self.maps.len() > 1 {
            let to_keep = self.current_level() - self.maps.last().unwrap().len();
            self.maps.pop();
            
            self.defs.truncate(to_keep);
            self.types.truncate(to_keep);
            self.names.truncate(to_keep);
            self.globals.truncate(saved_globals);
        }
        
        res
    }

    /// Define a new symbol in the current scope, maxing it's current De Brujin index 0. 
    /// The index will change as more symbols are introduced.
    /// If a symbol with this name already exists, return an Err.
    /// The only way to get symbol shadowing is to enter a new scope.
    pub fn define(&mut self, sym: &Spanned<Symbol>, val: Val, typ: Val) -> Result<(), LofyError> {
        if self.globals.is_global(sym.inner) {
            return Err(SemanticError::global_shadowing(
                self,
                &sym.inner,
                Some(sym.span)
            )
            .into());
        }
        let len = self.current_level();
        let curr_map = self.maps.last().unwrap();
        if let Some(first_use) = curr_map.get(sym) {
            return Err(SemanticError::name_collision(
                self,
                &sym.inner,
                Some(first_use.defined_at),
                Some(sym.span)
            )
            .into());
        }
        let curr_map = self.maps.last_mut().unwrap();
        curr_map.insert(sym.inner, SymInfo { stack_depth: len, defined_at: sym.span });
        self.defs.push(val);
        self.types.push(typ);
        self.names.push(sym.inner);
        Ok(())
    }

    /// Atomically defines multiple symbols in the current scope.
    /// Checks all symbols for collisions against the current scope and against
    /// each other before mutating the context.
    pub fn define_many(
        &mut self,
        defs: Vec<(Spanned<Symbol>, Val, Val)>,
    ) -> Result<(), LofyError> {
        let mut seen: HashMap<Symbol, SimpleSpan> = HashMap::with_capacity(defs.len());

        for (sym, _, _) in &defs {
            if self.globals.is_global(sym.inner) {
                return Err(SemanticError::global_shadowing(
                    self,
                    &sym.inner,
                    Some(sym.span),
                )
                .into());
            }
            let curr_map = self.maps.last().unwrap();
            if let Some(first_use) = curr_map.get(sym) {
                return Err(SemanticError::name_collision(
                    self,
                    &sym.inner,
                    Some(first_use.defined_at),
                    Some(sym.span),
                )
                .into());
            }
            if let Some(first_span) = seen.insert(sym.inner, sym.span) {
                return Err(SemanticError::name_collision(
                    self,
                    &sym.inner,
                    Some(first_span),
                    Some(sym.span),
                )
                .into());
            }
        }

        for (sym, val, typ) in defs {
            self.define(&sym, val, typ)?;
        }

        Ok(())
    }

    /// Define a new symbol with a neutral value. This is most commonly a function argument.
    /// The neutral value is NeutKind::Level(current_depth)
    /// It's current De Brujin index is 0. 
    /// The index will change as more symbols are introduced.
    /// If a symbol with this name already exists, return an Err.
    /// The only way to get symbol shadowing is to enter a new scope.
    pub fn define_neut(&mut self, sym: &Spanned<Symbol>, typ: Val) -> Result<(), LofyError> {
        let val = Val::neut(Neut::level(self.current_level()), typ.clone());
        self.define(sym, val, typ)
    }

    /// Define a new symbol (guaranteed to be unique) with a given type and a neutral value
    /// Return it's definition.
    pub fn define_neut_fresh(&mut self, typ: Val) -> Val {
        let sym = self.gen_fresh_sym();
        self.define_neut(&sym, typ).expect("Should never fail");
        let ind = self.sym_to_ind(sym.inner).expect("Should never fail");
        self.def(ind)
    }

    pub fn sym_to_ind(&self, sym: Symbol) -> Option<usize> {
        for map in self.maps.iter().rev() {
            if let Some(info) = map.get(&sym) {
                return Some(self.current_level() - info.stack_depth - 1)
            }
        }

        None
    }

    /// Find the De Bruijn index of a global symbol in the context stack.
    /// Global symbols (families and constructors) cannot be shadowed, so a direct
    /// symbol lookup always resolves to the global binding.
    pub fn global_to_ind(&self, global: GlobalId) -> Option<usize> {
        let sym = *self.globals.global_to_sym.get(global)?;
        self.sym_to_ind(sym)
    }

    pub fn def(&self, ind: usize) -> Val {
        self.defs[self.current_level() - ind - 1].clone()
    }

    pub fn typ(&self, ind: usize) -> Val {
        self.types[self.current_level() - ind - 1].clone()
    }

    pub fn name(&mut self, ind: usize) -> &str {
        let sym = self.names[self.current_level() - ind - 1];
        self.interner.resolve(&sym)
    }

    pub fn as_env(&self) -> &[Val] {
        self.defs.as_slice()
    }

    pub fn rc_env(&self) -> Rc<[Val]> {
        Rc::from(self.defs.as_slice())
    }

    fn gen_fresh_sym(&mut self) -> Spanned<Symbol> {
       let sym = self.interner.get_or_intern(&format!("@f{}", self.used_fresh));
       self.used_fresh += 1;
       with_empty_span(sym)
    }

    pub fn resolve(&mut self, sym: &Symbol) -> String {
        self.interner.resolve(sym).to_string()
    }

    pub fn resolve_global(&mut self, global: GlobalId) -> String {
        let sym = self.globals.global_to_sym[global];
        self.resolve(&sym)
    }

    pub fn resolve_level(&mut self, level: usize, ind: usize) -> String {
        let sym = self.names[self.names.len() + level - ind - 1];
        self.resolve(&sym)
    }

    /* Functions for context refinement */

    /// Saves `defs` and `types`, runs `f` in a new scope and then restores them afterwards.
    pub fn with_refinement<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved_defs = self.defs.clone();
        let saved_types = self.types.clone();
        let res = self.with_scope(f);
        self.defs = saved_defs;
        self.types = saved_types;
        res
    }

    /// Normalize a value `v` of type `t` by reading back in `self` and evaluating in `self.as_env()`.
    pub fn normalize(&mut self, v: &Val, t: &Val) -> Val {
        let expr = v.read_back(self, t);
        expr.eval(self.as_env())
    }

    /// Normalize a type value `t` by reading back as a type and evaluating in `self.as_env()`.
    pub fn normalize_type(&mut self, t: &Val) -> Val {
        let expr = t.read_back_type(self);
        expr.inner.eval(self.as_env())
    }

    /// Check whether the binder at depth `level` has been solved to a value.
    pub fn is_solved(&self, level: usize) -> bool {
        match self.defs[level].as_ref() {
            ValKind::Neut { neut, .. } => !matches!(neut.as_ref(), NeutKind::Level(l) if *l == level),
            _ => true,
        }
    }

    /// Set the neutral variable at `level` to `value`, then re-quote and re-evaluate
    /// all newer context entries (`i > level`) that could depend on it. This updates
    /// all dependent types.
    pub fn solve(&mut self, level: usize, value: Val) {
        self.defs[level] = value;
        for i in (level + 1)..self.current_level() {
            let new_typ = self.normalize_type(&self.types[i].clone());
            self.types[i] = new_typ.clone();
            let new_def = self.normalize(&self.defs[i].clone(), &new_typ);
            self.defs[i] = new_def;
        }
    }

}

/// Represents an execution environment where a De Brujin index can be resolved to a value
pub trait Env {
    fn lookup(&self, ind: usize) -> Val;
}

impl Env for &[Val] {
    fn lookup(&self, ind: usize) -> Val {
        self[self.len() - ind - 1].clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::universe_id::UniId;
    use crate::elaborator::evaluation::eval::Elim;

    #[test]
    fn with_scope_restores_stack_and_uncommitted_globals() {
        let mut ctx = Ctx::default();
        let x = with_empty_span(ctx.interner.get_or_intern("x"));
        ctx.define(&x, Val::universe(UniId::ZERO), Val::universe(UniId::ONE))
            .unwrap();
        let level_before = ctx.current_level();
        let globals_before = ctx.globals.len();

        let res: Result<(), &str> = ctx.with_scope(|ctx| {
            let y = with_empty_span(ctx.interner.get_or_intern("y"));
            ctx.define(&y, Val::universe(UniId::ONE), Val::universe(UniId::new(2)))
                .unwrap();
            let tmp_sym = ctx.interner.get_or_intern("Tmp");
            ctx.globals.define(tmp_sym);
            assert_eq!(ctx.current_level(), level_before + 1);
            assert_eq!(ctx.globals.len(), globals_before + 1);
            Err("abort")
        });

        assert!(res.is_err());
        assert_eq!(ctx.current_level(), level_before);
        assert_eq!(ctx.globals.len(), globals_before);
        let y_sym = ctx.interner.get_or_intern("y");
        assert!(ctx.sym_to_ind(y_sym).is_none());
        assert_eq!(ctx.sym_to_ind(x.inner), Some(0));
    }

    #[test]
    fn with_scope_allows_inner_shadowing_of_non_global() {
        let mut ctx = Ctx::default();
        let x = with_empty_span(ctx.interner.get_or_intern("x"));
        ctx.define(&x, Val::universe(UniId::ZERO), Val::universe(UniId::ONE))
            .unwrap();

        ctx.with_scope(|ctx| {
            ctx.define(&x, Val::universe(UniId::ONE), Val::universe(UniId::new(2)))
                .unwrap();
            assert_eq!(ctx.sym_to_ind(x.inner), Some(0));
            assert_eq!(ctx.def(0), Val::universe(UniId::ONE));
        });

        assert_eq!(ctx.sym_to_ind(x.inner), Some(0));
        assert_eq!(ctx.def(0), Val::universe(UniId::ZERO));
    }

    #[test]
    fn define_shifts_de_bruijn_indices_and_rejects_same_scope_collision() {
        let mut ctx = Ctx::default();
        let a = with_empty_span(ctx.interner.get_or_intern("a"));
        let b = with_empty_span(ctx.interner.get_or_intern("b"));
        ctx.define(&a, Val::universe(UniId::ZERO), Val::universe(UniId::ONE))
            .unwrap();
        ctx.define(&b, Val::universe(UniId::ONE), Val::universe(UniId::new(2)))
            .unwrap();

        assert_eq!(ctx.sym_to_ind(b.inner), Some(0));
        assert_eq!(ctx.sym_to_ind(a.inner), Some(1));
        assert_eq!(ctx.def(0), Val::universe(UniId::ONE));
        assert_eq!(ctx.def(1), Val::universe(UniId::ZERO));
        assert_eq!(ctx.name(0), "b");
        assert_eq!(ctx.name(1), "a");

        let err = ctx
            .define(&a, Val::universe(UniId::ZERO), Val::universe(UniId::ONE))
            .expect_err("duplicate in same scope must fail");
        assert!(matches!(
            err,
            LofyError::Semantic(SemanticError::NameCollision { symbol, .. }) if symbol == "a"
        ));
    }

    #[test]
    fn define_many_is_atomic_on_existing_and_duplicate_collisions() {
        let mut ctx = Ctx::default();
        let existing = with_empty_span(ctx.interner.get_or_intern("existing"));
        let fresh1 = with_empty_span(ctx.interner.get_or_intern("fresh1"));
        let fresh2 = with_empty_span(ctx.interner.get_or_intern("fresh2"));
        ctx.define(
            &existing,
            Val::universe(UniId::ZERO),
            Val::universe(UniId::ONE),
        )
        .unwrap();
        let level_before = ctx.current_level();

        // Collides with an already-defined symbol
        let err = ctx
            .define_many(vec![
                (fresh1, Val::universe(UniId::ZERO), Val::universe(UniId::ONE)),
                (existing, Val::universe(UniId::ZERO), Val::universe(UniId::ONE)),
            ])
            .expect_err("expected collision with existing symbol");
        assert!(matches!(
            err,
            LofyError::Semantic(SemanticError::NameCollision { symbol, .. }) if symbol == "existing"
        ));
        assert_eq!(ctx.current_level(), level_before);
        assert!(ctx.sym_to_ind(fresh1.inner).is_none());

        // Duplicate within the same batch
        let err = ctx
            .define_many(vec![
                (fresh2, Val::universe(UniId::ZERO), Val::universe(UniId::ONE)),
                (fresh2, Val::universe(UniId::ONE), Val::universe(UniId::new(2))),
            ])
            .expect_err("expected duplicate within batch");
        assert!(matches!(
            err,
            LofyError::Semantic(SemanticError::NameCollision { symbol, .. }) if symbol == "fresh2"
        ));
        assert_eq!(ctx.current_level(), level_before);
        assert!(ctx.sym_to_ind(fresh2.inner).is_none());
    }

    #[test]
    fn define_neut_fresh_creates_distinct_level_neutrals() {
        let mut ctx = Ctx::default();
        let v0 = ctx.define_neut_fresh(Val::universe(UniId::ZERO));
        let v1 = ctx.define_neut_fresh(Val::universe(UniId::ZERO));

        assert_eq!(
            v0,
            Val::neut(Neut::level(0), Val::universe(UniId::ZERO))
        );
        assert_eq!(
            v1,
            Val::neut(Neut::level(1), Val::universe(UniId::ZERO))
        );
        let n0 = ctx.name(0).to_string();
        let n1 = ctx.name(1).to_string();
        assert_ne!(n0, n1);
    }

    #[test]
    fn solve_updates_dependent_types_and_with_refinement_restores_context() {
        let mut ctx = Ctx::default();
        ctx.load_str(
            "
            data Nat { Z, S(n: Nat) }
            data Vec(E: Type)[Nat] {
                vnil -> Vec(E, Z),
                vcons(E, n: Nat, Vec(E, n)) -> Vec(E, S(n))
            }
            ",
        )
        .unwrap();

        let nat_sym = ctx.interner.get_or_intern("Nat");
        let z_sym = ctx.interner.get_or_intern("Z");
        let vec_sym = ctx.interner.get_or_intern("Vec");
        let nat_val = ctx.def(ctx.sym_to_ind(nat_sym).unwrap());
        let z_val = ctx.def(ctx.sym_to_ind(z_sym).unwrap());
        let vec_val = ctx.def(ctx.sym_to_ind(vec_sym).unwrap());

        let n_level = ctx.current_level();
        let n_sym = with_empty_span(ctx.interner.get_or_intern("n"));
        ctx.define_neut(&n_sym, nat_val.clone()).unwrap();
        let n_val = ctx.def(0);

        let vec_nat_n = vec_val.elim_app(vec![nat_val.clone(), n_val]);
        let vec_nat_z = vec_val.elim_app(vec![nat_val.clone(), z_val.clone()]);
        let v_sym = with_empty_span(ctx.interner.get_or_intern("v"));
        ctx.define_neut(&v_sym, vec_nat_n.clone()).unwrap();

        assert!(!ctx.is_solved(n_level));

        ctx.with_refinement(|ctx| {
            ctx.solve(n_level, z_val.clone());
            assert!(ctx.is_solved(n_level));
            // `v`'s stored type should now be normalized to `Vec(Nat, Z)`
            let v_ind = ctx.sym_to_ind(v_sym.inner).unwrap();
            assert_eq!(ctx.typ(v_ind), vec_nat_z);
        });

        // After `with_refinement`, both `n` and `v`'s type are restored
        assert!(!ctx.is_solved(n_level));
        let v_ind = ctx.sym_to_ind(v_sym.inner).unwrap();
        assert_eq!(ctx.typ(v_ind), vec_nat_n);
    }

    #[test]
    fn builtin_lookups_fail_when_unloaded_and_succeed_after_loading() {
        let mut ctx = Ctx::default();

        // Every builtin in `ALL` is interned, but none are defined until loaded.
        for builtin in LofyBuiltin::ALL {
            let err = ctx.builtin_to_ind(builtin).unwrap_err();
            assert!(matches!(err, LofyError::BuiltinErr { builtin: b } if b == builtin));
            assert!(err.to_string().contains(builtin.name()));

            let err = ctx.builtin_to_global(builtin).unwrap_err();
            assert!(matches!(err, LofyError::BuiltinErr { builtin: b } if b == builtin));
        }

        ctx.load_str("data Nat { Z, S(n: Nat) }").unwrap();

        let nat_sym = ctx.interner.get_or_intern("Nat");
        let z_sym = ctx.interner.get_or_intern(ZERO);
        let s_sym = ctx.interner.get_or_intern(SUCC);

        assert_eq!(ctx.builtin_to_ind(LofyBuiltin::NatFamily).unwrap(), ctx.sym_to_ind(nat_sym).unwrap());
        assert_eq!(ctx.builtin_to_ind(LofyBuiltin::Zero).unwrap(), ctx.sym_to_ind(z_sym).unwrap());
        assert_eq!(ctx.builtin_to_ind(LofyBuiltin::Succ).unwrap(), ctx.sym_to_ind(s_sym).unwrap());

        assert_eq!(ctx.builtin_to_global(LofyBuiltin::NatFamily).unwrap(), ctx.globals.sym_to_global[&nat_sym]);
        assert_eq!(ctx.builtin_to_global(LofyBuiltin::Zero).unwrap(), ctx.globals.sym_to_global[&z_sym]);
        assert_eq!(ctx.builtin_to_global(LofyBuiltin::Succ).unwrap(), ctx.globals.sym_to_global[&s_sym]);

        // Unloaded builtins still report BuiltinErr
        assert!(matches!(
            ctx.builtin_to_ind(LofyBuiltin::VecFamily),
            Err(LofyError::BuiltinErr { builtin: LofyBuiltin::VecFamily })
        ));
        assert!(matches!(
            ctx.builtin_to_global(LofyBuiltin::PairFamily),
            Err(LofyError::BuiltinErr { builtin: LofyBuiltin::PairFamily })
        ));
    }
}