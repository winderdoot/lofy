use std::slice;

use chumsky::span::SimpleSpan;

use crate::{elaborator::{checker::type_checker::Typed, context::Ctx, core_ast::Expr, data_types::GlobalId, evaluation::{neut::NeutKind, value::{Val, ValKind}}, recursion::{arg_rel::ArgRel, call_matrix::CallMtrx}}, errors::{lofy::LofyError, recursion::RecursionError}};

impl Ctx {
    pub(super) fn app_with_collector(
        &mut self,
        args: &[Val],
        args_types: &[Val],
        rator: &Expr,
        span: SimpleSpan
    ) -> Result<(), LofyError> {
        let Some(collector) = &self.collector else {
            return Ok(())
        };

        if let Expr::Ind(i) = rator
        && let ValKind::Neut { ref neut, typ: _ } = *self.def(*i).clone()
        && let NeutKind::Level(lvl) = neut.as_ref()
        && *lvl == collector.fun_lvl() {} else {
            return Ok(())
        }

        let args_lvls = collector.args_lvls().clone();
        if args_lvls.len() != args.len() {
            return Err(RecursionError::invalid_use(span).into());
        }

        let mut normalized_og_args = Vec::new();
        for lvl in args_lvls {
            let ind = self.current_level() - lvl - 1;
            let arg_def = self.def(ind);
            let typ = self.typ(ind);
            normalized_og_args.push(self.normalize(&arg_def, &typ));
        }

        let mut mtrx = CallMtrx::new(args.len());

        for (j, (arg, typ)) in args.iter().zip(args_types).enumerate() {
            let arg = self.normalize(arg, typ);
            for (i, og_arg) in normalized_og_args.iter().enumerate() {
                mtrx[(i, j)] = self.calc_rel(&arg, og_arg);
            }
        }

        self.collector.as_mut().unwrap().add_matrix(mtrx);

        Ok(())
    }

    pub(super) fn calc_rel(&self, v: &Val, w: &Val) -> ArgRel {
        if v == w {
            return ArgRel::Eq;
        } 
        
        let Some((g_w, args_w)) = self.deconstruct_glob_app(w) else {
            return ArgRel::None;
        };

        if let Some((g_v, args_v)) = self.deconstruct_glob_app(v) && g_w == g_v {
            let mut rel = ArgRel::Eq;
            for (v, w) in args_v.iter().zip(args_w) {
                rel = ArgRel::compose(&rel, &self.calc_rel(&v.inner, &w.inner));
                if rel == ArgRel::None {
                    break;
                }
            }
            
            if rel != ArgRel::None {
                return rel;
            }
        }
        
        let family = &self.globals.constructors[&g_w].family;
        if args_w.iter().any(|arg| { 
            (self.calc_rel(v, &arg.inner) != ArgRel::None) || self.pi_type_elim_test(v, arg, family)
        }) {
            ArgRel::Lt
        } else {
            ArgRel::None
        }
    }

    fn deconstruct_glob_app<'a>(&self, v: &'a Val) -> Option<(GlobalId, &'a[Typed<Val>])> {
        if let ValKind::Neut { neut, typ: _ } = v.as_ref() 
        && let NeutKind::App { fun, args } = neut.as_ref()
        && let NeutKind::Global(g) = fun.as_ref() {
            let ctr = &self.globals.constructors.get(g)?;
            let params_num = &self.globals.families[&ctr.family].params.len();
            
            if args.len() != params_num + ctr.num_fields {
                return None;
            }

            Some((*g, &args[args.len() - ctr.num_fields..]))
        } else {
            None
        }
    }

    fn pi_type_elim_test(&self, v: &Val, q: &Typed<Val>, family: &GlobalId) -> bool {
        let ValKind::PiType { range, .. } = q.typ.inner.as_ref() else { return false };
        let ValKind::Neut { neut, .. } = v.as_ref() else { return false };
        let mut f = neut;
        let mut collected_args = Vec::new();
        while let NeutKind::App { fun, args } = f.as_ref() {
            if let NeutKind::Global(_) = fun.as_ref() {
                break;
            }
            collected_args.extend(args.iter().rev());
            f = fun;
        }

        let NeutKind::Level(lvl) = f.as_ref() else { return false };
        let f_val = self.def(self.current_level() - lvl - 1);
        if self.calc_rel(&f_val, &q.inner) == ArgRel::None {
            return false
        }

        let mut iter_range = range.clone();
        let mut final_type = None;
        for (i, arg) in collected_args.iter().rev().enumerate() {
            let x = iter_range.apply(slice::from_ref(&arg.inner));
            if i != collected_args.len() - 1 {
                let ValKind::PiType { range, .. } = x.as_ref() else {
                    return false
                };
                iter_range = range.clone();
            } else {
                final_type = Some(x);
            }
        }
        let Some(final_type) = final_type else {
            return false
        };
        
        self.is_in_family(&final_type, family)
    }

    fn is_in_family(&self, val: &Val, family: &GlobalId) -> bool {
        let ValKind::Neut { neut, .. } = val.as_ref() else {
            return false
        };

        let g = match neut.as_ref() {
            NeutKind::Global(g) => g,
            NeutKind::App { fun, .. } => {
                let NeutKind::Global(g) = fun.as_ref() else {
                    return false
                };
                g
            },
            _ => return false,
        };

        g == family
    }
}