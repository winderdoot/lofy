use std::{collections::HashMap, rc::Rc};

use chumsky::span::Spanned;

use crate::{common::{interner::Symbol, universe_id::UniId}, elaborator::{checker::{Type, TypeChecker, Typed}, context::Ctx, core_ast::Expr, errors::{LofyError, TypeError}, evaluation::value::{Eval, Neut, NeutMaker, Val, ValMaker}, read_back::ReadBackType}, parsing::ast::{DataDecl, DataMaker}};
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

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Constructor {
    pub name: Spanned<Symbol>,
    pub def: Val,
    pub typ: Val,
    pub global: GlobalId
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TypeConstructor {
    pub base: Constructor,
    pub params: Vec<Param>,
    pub indices: Vec<Type<Val>>
}

impl TypeConstructor {
    /// Modifies the context. Should be called via [`Ctx::with_scope`]
    pub fn from_decl(ctx: &mut Ctx, decl: &DataDecl) -> Result<Self, LofyError> {
        let DataDecl { name, params, indices, makers: _ } = decl;
        let prev_env = ctx.as_env().to_vec();

        let mut arg_types = vec![];
        let mut param_names = vec![];
        let mut param_types = vec![];
        let mut index_types = vec![];
        /* Introduce all parameters and check their types */
        for spanned_arg in params {
            let Spanned { inner: arg, span: _ } = spanned_arg;
            let FullArg { name: arg_name, typ: arg_typ } = arg;
            let out_arg_type = ctx.check_type(arg_typ)?;
            let arg_typ_val = out_arg_type.eval(ctx.as_env());

            ctx.define_neut(arg_name, arg_typ_val.clone())?;

            let typ = Type::new(arg_typ_val, out_arg_type.uni);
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

        let tconstr_glob = ctx.globals.define(**name);
        let tconstr_typ = if !arg_types.is_empty() {
            /* TODO: Algorithm to calculate universe of the tconstr application */
            ctx.calc_fun_type(&prev_env, &arg_types, &Type::new(Expr::Universe(UniId::ZERO), UniId::ONE))
        } else {
            Val::universe(UniId::ZERO)
        };
        let tconstr_val = Val::neut(tconstr_typ.clone(), Neut::global(tconstr_glob));

        /* Temporarily insert the type constructor into context.
        * This is so that individual data constructors can make use of
        * it's type and value. It will be dropped with the declaration scope
        * and reintroduced later. The data constructors don't mind this as the type and value
        * will remain consistent with the new definitions that happen at the end of this function. */

        Ok(
            TypeConstructor { 
                base: Constructor { 
                    name: name.clone(), 
                    def: tconstr_val, 
                    typ: tconstr_typ, 
                    global: tconstr_glob
                },
                params: param_names
                    .into_iter()
                    .zip(param_types.into_iter())
                    .map(|(sym, typ)| Param::new(sym.clone(), typ))
                    .collect::<Vec<_>>(),
                indices: index_types
            }
        )

    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DataConstructor {
    pub base: Constructor,
    // params: Vec<Type<Val>>,
    // fields: Vec<Type<Val>>
}

impl DataConstructor {
    fn bare_data_constructor(ctx: &mut Ctx, tc: &TypeConstructor, data_decl: &Spanned<DataMaker>) -> Result<DataConstructor, LofyError> {
        let DataMaker { name, args: _, range } = &**data_decl;

        if let None = range.as_ref() && !tc.indices.is_empty() {
            return Err(TypeError::DataConstructorReturnTypeMissing {
                span: data_decl.span,
                names: ctx.get_names()
            }.into())
        }

        let dconstr_glob = ctx.globals.define(**name);
        let dconstr_typ = Val::neut(Val::universe(UniId::ZERO), Neut::global(tc.base.global));
        let dconstr_val = Val::neut(dconstr_typ.clone(), Neut::global(dconstr_glob));

        Ok(
            DataConstructor { 
                base: Constructor { 
                    name: name.clone(), 
                    def: dconstr_val, 
                    typ: dconstr_typ, 
                    global:  dconstr_glob
                }
            }
        )
    }

    fn normal_data_constructor(ctx: &mut Ctx, tc: &TypeConstructor, data_decl: &Spanned<DataMaker>) -> Result<DataConstructor, LofyError> {
        let DataMaker { name, args, range: _ } = &**data_decl;
        let prev_env = ctx.rc_env();

        /* Each data constructor has it's own scope for
        * introducing new binders */
        ctx.with_scope(|ctx| -> Result<Self, LofyError> {
            let mut data_ctr_arg_types = tc.params
                .iter()
                .map(|p| p.typ.clone())
                .collect::<Vec<_>>();
            // TODO: is this even needed?
            // TODO: is it good idea to have original spans here? Alternative: define_neut_fresh
            for p in tc.params.iter() {
                ctx.define_neut(&p.name, p.typ.inner.clone())?;
            }

            /* If an argument is named then we introduce it into scope,
            * collect the type anyway. */
            for arg in args {
                let Spanned { inner, span: _ } = arg;
                let AnonArg { name, typ } = inner;
                let out_arg_type = ctx.check_type(typ)?;
                let arg_typ_val = out_arg_type.eval(ctx.as_env());

                if let Some(name) = name {
                    ctx.define_neut(&name, arg_typ_val.clone())?;
                }

                data_ctr_arg_types.push(Type::new(arg_typ_val, out_arg_type.uni));
            }

            /* If provided, get the returned type of the data constructor */
            let range = Self::get_data_constructor_range(ctx, tc, data_decl)?;

            /* Create the type signature of the data constructor, prepending parameters from 
                * the top of the data type declaration. */
            let dconstr_glob = ctx.globals.define(**name);
            let dconstr_typ = ctx.calc_fun_type(&prev_env, &data_ctr_arg_types, &range);
            let dconstr_val = Val::neut(dconstr_typ.clone(), Neut::global(dconstr_glob));

            Ok(
                DataConstructor { 
                    base: Constructor {
                        name: name.clone(), 
                        def: dconstr_val, 
                        typ: dconstr_typ, 
                        global:  dconstr_glob
                    }
                }
            )
        })
    }

    pub fn get_data_constructor_range(ctx: &mut Ctx, tc: &TypeConstructor, data_decl: &Spanned<DataMaker>) -> Result<Type<Expr>, LofyError> {
        data_decl.range
            .as_ref()
            .map(|range| {
                ctx.match_expr_to_data_type(
                    range, 
                    tc.base.global, 
                    &tc.params
                        .iter()
                        .map(|p| { p.name.inner })
                        .collect::<Vec::<Symbol>>(),
                    tc.indices.len()
                )
            })
            /* If not, get it by taking the value of the type constructor
            * and applying a list of it's parameters to itself */
            .unwrap_or_else(|| -> Result<Type<Expr>, LofyError> {
                if !tc.indices.is_empty() {
                    return Err(TypeError::DataConstructorReturnTypeMissing {
                        span: data_decl.span,
                        names: ctx.get_names()
                    }.into())
                }
                
                let tc_typed_params = tc.params 
                    .iter()
                    .map(|p| {
                        let i = ctx.sym_to_ind(p.name.inner).unwrap();
                        let typ = ctx.typ(i);
                        Typed::new(ctx.def(i), typ.clone(), ctx.expect_uni(&typ))
                    })
                    .collect::<Vec<_>>();
                
                let range_val = if tc.params.is_empty() {
                    Val::neut(Val::universe(UniId::ZERO), Neut::global(tc.base.global))
                } else {
                    Val::neut(
                        Val::universe(UniId::ZERO), 
                        Neut::app(Neut::global(tc.base.global), Rc::from(tc_typed_params))
                    )
                };
                let range_out = range_val.read_back_type(ctx);     
                Ok(range_out)
            })
    }

    pub fn from_decl(ctx: &mut Ctx, tc: &TypeConstructor, data_decl: &Spanned<DataMaker>) -> Result<Self, LofyError> {        
        if data_decl.args.is_empty() && tc.params.is_empty() {
            Self::bare_data_constructor(ctx, tc, data_decl)
        } else {
            Self::normal_data_constructor(ctx, tc, data_decl)
        }
    }
}


// #[derive(Clone, PartialEq, Eq, Debug)]
// pub struct TypeConstr {
//     pub constructors: Vec<GlobalId>
// }

// #[derive(Clone, PartialEq, Eq, Debug)]
// pub struct DataConstr {

// }


/// Collection of metadata regarding global symbols,
/// used to implement Values for data and type constructors
#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct Globals {
    /* Counter of global symbols */
    globals: usize,
    pub sym_to_global: HashMap<Symbol, GlobalId>,
    pub global_to_sym: Vec<Symbol>,
    // type_constructors: HashMap<GlobalId, TypeConstr>,
    // data_constructors: HashMap<GlobalId, DataConstr>
}

impl Globals {
    /// Define a global symbol and return it's index.
    /// Global symbols are used to back up Neut::global values
    /// Ctx stores a mapping between Symbols and globals
    pub fn define(&mut self, sym: Symbol) -> GlobalId { 
        self.sym_to_global.insert(sym, self.globals);
        self.global_to_sym.push(sym);
        let ret = self.globals;
        self.globals += 1;
        ret
    }

    // pub fn add_type_constructor(&mut self, type_constr: GlobalId, data_constr: Vec<GlobalId>) {
    //     self.type_constructors.insert(type_constr, TypeConstr { constructors: data_constr });
    // }
}