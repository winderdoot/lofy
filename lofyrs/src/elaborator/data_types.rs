use std::{collections::HashMap, rc::Rc};

use chumsky::span::{Spanned};

use crate::{
    common::{interner::Symbol, universe_id::UniId},
    elaborator::{
        checker::{Type, TypeChecker, Typed},
        context::Ctx,
        core_ast::Expr,
        evaluation::{
            eval::Eval,
            neut::{Neut, NeutKind, NeutMaker},
            value::{Val, ValKind, ValMaker},
        },
        positivity::ParamUniformity,
        read_back::ReadBackType,
    },
    errors::{lofy::LofyError, semantic::SemanticError, r#type::TypeError, value::ValueError},
    parsing::ast::{DataDecl, DataMaker, RawExpr},
};
use crate::parsing::ast::{FullArg, AnonArg};

pub type GlobalId = usize;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Param {
    pub name: Spanned<Symbol>,
    pub typ: Type<Val>
}

impl Param {
    pub fn new(name: Spanned<Symbol>, typ: Type<Val>) -> Self {
        Self {
            name,
            typ,
        }
    }
}

/// Represents Families (type constructor) and constructor (data constructor) globals.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GlobalDef {
    pub name: Spanned<Symbol>,
    pub def: Val,
    pub typ: Val,
    pub global: GlobalId
}

/// A user defined data type family (a type constructor).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Family {
    pub base: GlobalDef,
    pub params: Vec<Param>,
    pub indices: Vec<Type<Val>>,
    /// Universe that an instantiated value of the type constructor inhabits.
    pub uni: UniId,
    /// GlobalIds of data constructors in declaration order.
    pub constructors: Vec<GlobalId>,
    /// Whether all recursive occurrences preserve the declared parameters.
    pub param_uniformity: ParamUniformity,
}

impl Family {
    pub fn from_decl(ctx: &mut Ctx, decl: &DataDecl, uni: UniId) -> Result<Self, LofyError> {
        let global = ctx.globals.define(*decl.name);
        ctx.with_scope(|ctx| {

            ctx.define_neut_fresh(Val::universe(uni));
            let DataDecl { name, params, indices, makers: _ } = decl;

            let (arg_types, param_names, param_types, index_types)
            = ctx.with_scope(|ctx| -> Result<_, LofyError> {
                let mut arg_types = vec![];
                let mut param_names = vec![];
                let mut param_types = vec![];
                let mut index_types = vec![];

                /* Check type of all paramterers */
                for spanned_arg in params {
                    let Spanned { inner: arg, span: _ } = spanned_arg;
                    let FullArg { name: arg_name, typ: arg_typ } = arg;
                    if arg_name.inner == name.inner {
                        return Err(SemanticError::global_shadowing(ctx, &arg_name.inner, Some(arg_name.span)).into());
                    }
                    let out_arg_type = ctx.check_type(arg_typ)?;
                    let arg_typ_val = out_arg_type.eval(ctx.as_env());
                    let typ = Type::new(arg_typ_val.clone(), out_arg_type.uni);

                    ctx.define_neut(arg_name, arg_typ_val)?;

                    arg_types.push(typ.clone());
                    param_types.push(typ);
                    param_names.push(arg_name);
                }

                /* Indices are not brought into scope, but still need their types checked */
                for arg_typ in indices {
                    let out_arg_type = ctx.check_type(arg_typ)?;
                    let arg_typ_val = out_arg_type.eval(ctx.as_env());

                    let index_typ = Type::new(arg_typ_val, out_arg_type.uni);
                    arg_types.push(index_typ.clone());
                    index_types.push(index_typ);
                }

                Ok((arg_types, param_names, param_types, index_types))
            })?;

            let family_typ = if !arg_types.is_empty() {
                ctx.calc_fun_type(&arg_types, &Type::new(Expr::Universe(uni), uni.next()))
            } else {
                Val::universe(uni)
            };
            let family_val = Val::neut(Neut::global(global), family_typ.clone());

            Ok(
                Family {
                    base: GlobalDef {
                        name: *name,
                        def: family_val,
                        typ: family_typ,
                        global
                    },
                    params: param_names
                        .into_iter()
                        .zip(param_types)
                        .map(|(sym, typ)| Param::new(*sym, typ))
                        .collect::<Vec<_>>(),
                    indices: index_types,
                    uni,
                    constructors: vec![],
                    param_uniformity: ParamUniformity::Uniform,
                }
            )
        })
    }

    pub fn check_constructor_range(
        &self,
        ctx: &mut Ctx,
        target: &Spanned<RawExpr>,
    ) -> Result<Type<Expr>, LofyError> {
        let target_out = ctx.check_type(target)?;
        let target_val = target_out.eval(ctx.as_env());
        let target_ret = target_val.read_back_type(ctx);

        /* We have to ensure that:
         * 1. The expression returned by a constructor is a type
         * 2. The expressions value is a neutral application of the family constructor or a Global
         * Note: Ctx::check already ensures that the types of the values
         * in the application are correct. We still need to check that each
         * argument that corresponds to a parameter is exactly the same as
         * in the declaration of the type. */   
        
        let ValKind::Neut { typ: _, neut } = target_val.as_ref() else {
            return Err(ValueError::expected_str(
                ctx,
                target.span,
                "type that is being defined",
                &target_ret.inner
            )
            .into());
        };
        
        if let NeutKind::Global(glob) = neut.as_ref() {
            if *glob != self.base.global {
                let glob_name = ctx.resolve_global(self.base.global);
                return Err(ValueError::expected_str(
                    ctx,
                    target.span,
                    glob_name,
                    &target_ret.inner
                )
                .into());
            }
            return Ok(target_ret)
        }

        let NeutKind::App { fun, args } = neut.as_ref() else {
            return Err(ValueError::expected_str(
                ctx,
                target.span,
                "a neutral application or global",
                &target_ret.inner
            )
            .into());
        };
        let NeutKind::Global(glob) = fun.as_ref() else {
            let glob_name = ctx.resolve_global(self.base.global);
            return Err(ValueError::expected_str(
                ctx,
                target.span,
                glob_name,
                &target_ret.inner
            )
            .into());
        };

        if *glob != self.base.global {
            let glob_name = ctx.resolve_global(self.base.global);
            return Err(ValueError::expected_str(
                ctx,
                target.span,
                glob_name,
                &target_ret.inner,
            )
            .into());
        }

        if args.len() != self.params.len() + self.indices.len() {
            return Err(ValueError::expected_str(
                ctx,
                target.span,
                format!("'{}' parameters", self.params.len()),
                &target_ret.inner,
            )
            .into());
        }
        
        let errs = args
            .iter()
            .zip(self.params.iter())
            .filter_map(|(arg, param)| {
                let i = ctx.sym_to_ind(*param.name).unwrap();
                let expected = ctx.def(i);
                if arg.inner != expected {
                    return Some(
                        ValueError::expected_str(
                            ctx,
                            target.span,
                            format!("'{}' parameters", self.params.len()),
                            &target_ret.inner,
                        )
                        .into(),
                    );
                }
                None
            })
            .collect::<Vec<LofyError>>();

        if !errs.is_empty() {
            Err(LofyError::Many(errs))
        } else {
            Ok(target_ret)
        }
    }

    /// Infers the field universe with this family already bound in the context.
    ///
    /// Pass 1 binds the family at `UniId::ZERO` to compute the minimum universe required
    /// by non-recursive parts of constructor fields; pass 2 then rebuilds and re-checks
    /// all constructors at that inferred universe.
    pub fn infer_universe(
        &self,
        ctx: &mut Ctx,
        decl: &DataDecl,
    ) -> Result<UniId, LofyError> {
        let mut universe = UniId::ZERO;

        for maker in &decl.makers {
            let constructor_universe = ctx.with_scope(|ctx| -> Result<_, LofyError> {
                for param in &self.params {
                    ctx.define_neut(&param.name, param.typ.inner.clone())?;
                }

                let mut universe = UniId::ZERO;
                for arg in &maker.args {
                    let AnonArg { name, typ } = &arg.inner;
                    let checked_type = ctx.check_type(typ)?;
                    let type_val = checked_type.eval(ctx.as_env());
                    universe = UniId::max(universe, checked_type.uni);

                    if let Some(name) = name {
                        if name.inner == self.base.name.inner {
                            return Err(SemanticError::global_shadowing(ctx, &name.inner, Some(name.span)).into());
                        }
                        ctx.define_neut(name, type_val)?;
                    } else {
                        ctx.define_neut_fresh(type_val);
                    }
                }
                Ok(universe)
            })?;
            universe = UniId::max(universe, constructor_universe);
        }
        Ok(universe)
    }
}

/// A value constructor of a family (what was `DataConstructor`), e.g. `vcons`, `same`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Constructor {
    pub base: GlobalDef,
    /// The family this constructor belongs to.
    pub family: GlobalId,
    /// Number of non-parameter fields (`data_decl.args.len()`).
    pub num_fields: usize,
}

impl Constructor {
    pub fn from_decl(ctx: &mut Ctx, family: &Family, data_decl: &Spanned<DataMaker>) -> Result<Self, LofyError> {
        if data_decl.args.is_empty() && family.params.is_empty() {
            Self::bare_constructor(ctx, family, data_decl)
        } else {
            Self::normal_constructor(ctx, family, data_decl)
        }
    }

    fn bare_constructor(ctx: &mut Ctx, family: &Family, data_decl: &Spanned<DataMaker>) -> Result<Constructor, LofyError> {
        let DataMaker { name, args: _, range: _ } = &**data_decl;

        let range = Self::constructor_range(ctx, family, data_decl)?;
        let constr_typ = range.eval(ctx.as_env());
        let constr_glob = ctx.globals.define(**name);
        let constr_val = Val::neut(Neut::global(constr_glob), constr_typ.clone());

        Ok(
            Constructor {
                base: GlobalDef {
                    name: *name,
                    def: constr_val,
                    typ: constr_typ,
                    global: constr_glob
                },
                family: family.base.global,
                num_fields: 0,
            }
        )
    }

    fn normal_constructor(ctx: &mut Ctx, family: &Family, data_decl: &Spanned<DataMaker>) -> Result<Constructor, LofyError> {
        let DataMaker { name, args, range: _ } = &**data_decl;
        let num_fields = args.len();

        /* Each constructor has its own scope for introducing new binders */
        let (constr_arg_types, range) = ctx.with_scope(|ctx| -> Result<_, LofyError> {
            for param in &family.params {
                ctx.define_neut(&param.name, param.typ.inner.clone())?;
            }
            
            let mut constr_arg_types = family.params
                .iter()
                .map(|p| p.typ.clone())
                .collect::<Vec<_>>();

            /* If an argument is named then we introduce it into scope,
            * collect the type anyway. */
            for arg in args {
                let Spanned { inner, span: _ } = arg;
                let AnonArg { name, typ } = inner;
                let out_arg_type = ctx.check_type(typ)?;
                let arg_typ_val = out_arg_type.eval(ctx.as_env());

                if let Some(name) = name {
                    if name.inner == family.base.name.inner {
                        return Err(SemanticError::global_shadowing(ctx, &name.inner, Some(name.span)).into());
                    }
                    ctx.define_neut(name, arg_typ_val.clone())?;
                } else {
                    ctx.define_neut_fresh(arg_typ_val.clone());
                }

                constr_arg_types.push(Type::new(arg_typ_val, out_arg_type.uni));
            }

            /* If provided, get the returned type of the constructor else calculate it */
            let range = Self::constructor_range(ctx, family, data_decl)?;

            /* Create the type signature of the constructor, prepending parameters from
                * the top of the data type declaration. */
            Ok((constr_arg_types, range))
        })?;

        let constr_glob = ctx.globals.define(**name);
        let constr_typ = ctx.calc_fun_type(&constr_arg_types, &range);
        let constr_val = Val::neut(Neut::global(constr_glob), constr_typ.clone());

        Ok(
            Constructor {
                base: GlobalDef {
                    name: *name,
                    def: constr_val,
                    typ: constr_typ,
                    global: constr_glob
                },
                family: family.base.global,
                num_fields,
            }
        )
    }

    pub fn constructor_range(ctx: &mut Ctx, family: &Family, data_decl: &Spanned<DataMaker>) -> Result<Type<Expr>, LofyError> {
        data_decl.range
            .as_ref()
            .map(|range| family.check_constructor_range(ctx, range))
            /* If not, get it by taking the value of the family
             * and applying a list of its parameters to itself */
            .unwrap_or_else(|| -> Result<Type<Expr>, LofyError> {
                if !family.indices.is_empty() {
                    return Err(TypeError::data_constructor_return_type_missing(data_decl.span).into())
                }

                let family_typed_params = family.params
                    .iter()
                    .map(|p| {
                        let i = ctx.sym_to_ind(p.name.inner).unwrap();
                        let typ = ctx.typ(i);
                        Typed::new(ctx.def(i), typ.clone(), ctx.expect_uni(&typ))
                    })
                    .collect::<Vec<_>>();

                let range_val = if family.params.is_empty() {
                    Val::neut(Neut::global(family.base.global), Val::universe(family.uni))
                } else {
                    Val::neut(
                        Neut::app(Neut::global(family.base.global), Rc::from(family_typed_params)),
                        Val::universe(family.uni),
                    )
                };
                let range_out = range_val.read_back_type(ctx);
                Ok(range_out)
            })
    }
}


/// Collection of metadata regarding global symbols,
/// used to implement Values for data and type constructors
#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct Globals {
    /// Counter of global symbols
    globals: usize,
    pub sym_to_global: HashMap<Symbol, GlobalId>,
    pub global_to_sym: Vec<Symbol>,
    /// Registered data type families.
    pub families: HashMap<GlobalId, Family>,
    /// Registered data constructors.
    pub constructors: HashMap<GlobalId, Constructor>,
}

impl Globals {

    /// Return a `Vec` of symbols for each global in increasing order
    pub fn get_symbols(&self) -> Vec<Symbol> {
        (0..self.globals)
            .into_iter()
            .map(|i| self.global_to_sym[i])
            .collect()
    }

    /// Allocate a global symbol ID and return its index.
    /// Global symbols are used to back up Neut::global values.
    /// The symbol is recorded in `sym_to_global` once the family is committed
    /// via `register_family`.
    pub fn define(&mut self, sym: Symbol) -> GlobalId {
        self.global_to_sym.push(sym);
        let ret = self.globals;
        self.globals += 1;
        ret
    }

    /// Return the number of allocated global symbols.
    pub fn len(&self) -> usize {
        self.globals
    }

    pub fn is_empty(&self) -> bool {
        self.globals != 0
    }

    /// Roll back any uncommitted global symbol IDs allocated since `len`.
    pub fn truncate(&mut self, len: usize) {
        debug_assert!(len <= self.globals);
        self.global_to_sym.truncate(len);
        self.globals = len;
    }

    /// Returns `true` if `sym` is a registered global family or data constructor.
    pub fn is_global(&self, sym: Symbol) -> bool {
        self.sym_to_global.contains_key(&sym)
    }

    /// Register a family together with its constructors (in declaration order).
    /// Called from `interpret_data_decl` after all constructors are built.
    pub fn register_family(&mut self, mut family: Family, constructors: Vec<Constructor>) {
        let fam_id = self.define(family.base.name.inner);
        debug_assert_eq!(fam_id, family.base.global);

        family.constructors = constructors.iter().map(|c| c.base.global).collect();
        self.sym_to_global.insert(family.base.name.inner, family.base.global);
        self.families.insert(family.base.global, family);

        for constr in constructors {
            let ctr_id = self.define(constr.base.name.inner);
            debug_assert_eq!(ctr_id, constr.base.global);
            
            self.sym_to_global.insert(constr.base.name.inner, constr.base.global);
            self.constructors.insert(constr.base.global, constr);
        }
    }
}
