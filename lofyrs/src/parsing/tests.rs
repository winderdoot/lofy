#[cfg(test)]
mod test {
    use chumsky::{Parser, extra::{SimpleState}};

    use crate::{common::interner::{Interner}};
    use crate::parsing::ast::{DoStmt, MatchBranch, RawExpr, SUCC, ZERO};
    use std::assert_matches;
    use crate::parsing::parser::*;
    use test_case::test_case;

    macro_rules! prepare_state {
    ($interner:ident, $state:ident) => {
        let mut $interner = Interner::default();
        let mut $state = SimpleState(&mut $interner);
    };
}

    fn assert_ident(exp: &RawExpr, string: &str, state: &mut SimpleState<&mut Interner>) {
        match exp {
            RawExpr::Ident(symbol) => {
                assert_eq!(state.resolve(&symbol), string, "Expected identifier '{}'", string)
            },
            _ => panic!("Expected identifier '{string}', got {:?}", exp)
        }
    }

    fn assert_universe(exp: &RawExpr, id: UniId) {
        match exp {
            RawExpr::Universe(uni_id) => assert_eq!(id, *uni_id),
            _ => panic!("Expected universe: 'Type({id})'")
        }
    }

    fn assert_num(mut exp: &RawExpr, mut expected: u64, state: &mut SimpleState<&mut Interner>) {
        while expected != 0 {
            exp = match exp {
                RawExpr::Application { exp, args } => {
                    assert_ident(exp.as_ref(), SUCC, state);
                    assert_eq!(args.len(), 1);
                    &args[0]
                },
                _ => panic!()
            };
            
            expected -= 1;
        }

        assert_ident(exp, ZERO, state);
    }

    #[test_case("abc123")]
    #[test_case("snake_case")]
    #[test_case("_underscore_start")]
    fn parse_ident_returns_ok(input: &str) {
        prepare_state!(interner, state);
        let result = ident().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());
        assert_matches!(*result.unwrap(), RawExpr::Ident(_));
    }

    #[test_case("  abc123")]
    #[test_case("-snake_case")]
    #[test_case("_under scor e_start")]
    fn parse_ident_has_errors(input: &str) {
        prepare_state!(interner, state);
        let result = ident().parse_with_state(input, &mut state);

        assert!(result.has_errors());
        assert!(!result.has_output());
    }

    #[test]
    fn parse_expr_returns_ident() {
        prepare_state!(interner, state);
        let e = "some_ident";
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());
        assert_eq!(*result.unwrap(), RawExpr::Ident(state.get_or_intern(e)));
    }

    #[test]
    fn parse_decl_differentiates_ident_and_import() {
        prepare_state!(interner, state);
        let e = "import \"x\";";
        let result = decl().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());   

        let RawItem::Import(x) = &*result.unwrap() else {
            panic!();
        };

        assert_eq!(&x.inner, "x");
    }

    #[test_case("fun_name()"   ; "v1")]
    #[test_case("fun_name()()" ; "v2")]
    #[test_case("(fun_name)()" ; "v3")]
    fn parse_expr_application_0_arg_fails(e: &str) {
        prepare_state!(interner, state);
        let result = expr().parse_with_state(e, &mut state);

        assert!(result.has_errors());
        assert!(!result.has_output());
    }

    #[test_case("fun_name(arg1,arg2,arg3)"          ; "ver1")]
    #[test_case("fun_name(arg1   , arg2  ,arg3  )"; "ver2")]
    #[test_case("fun_name(  arg1  ,arg2 , arg3)"  ; "ver3")]
    #[test_case("fun_name(  arg1,arg2,arg3  )"    ; "ver4")]
    #[test_case("fun_name(  arg1  , arg2 ,arg3 )" ; "ver5")]
    #[test_case("fun_name(  arg1  , arg2, arg3)"  ; "ver6")]
    fn parse_expr_returns_ident_application(e: &str) {
        prepare_state!(interner, state);
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        match result.unwrap().inner {
            RawExpr::Application { exp, args } => {
                assert_ident(&exp, "fun_name", &mut state);
                
                for i in 1..=3 {
                    let arg_name = format!("arg{i}");
                    assert_ident(&args[i-1], &arg_name, &mut state);
                }
            }
            _ => panic!("Expected application expression")
        };
    }

    #[test]
    fn parse_pair_with_application_v1() {
        let e = "fun_name(  (arg1, arg2) , arg3)";

        prepare_state!(interner, state);
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let RawExpr::Application { exp, args } = result.unwrap().inner else {
            panic!();
        };
        assert_ident(&exp.inner, "fun_name", &mut state);
        assert_eq!(args.len(), 2);
        let RawExpr::Pair { fst, snd } = &args[0].inner else {
            panic!();
        };
        assert_ident(fst.as_ref(), "arg1", &mut state);
        assert_ident(snd.as_ref(), "arg2", &mut state);
        assert_ident(&args[1].inner, "arg3", &mut state);
    }

    #[test]
    fn parse_pair_with_application_v2() {
        let e = "fun_name((  arg1, arg2))";

        prepare_state!(interner, state);
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let RawExpr::Application { exp, args } = result.unwrap().inner else {
            panic!();
        };
        assert_ident(&exp.inner, "fun_name", &mut state);
        assert_eq!(args.len(), 1);
        let RawExpr::Pair { fst, snd } = &args[0].inner else {
            panic!();
        };
        assert_ident(fst.as_ref(), "arg1", &mut state);
        assert_ident(snd.as_ref(), "arg2", &mut state);
    }

    #[test]
    fn parse_pair_with_application_v3_should_fail() {
        /* This is illegal now and should fail */
        let e = "(a, b  )(  c, d)";

        prepare_state!(interner, state);
        let result = expr().parse_with_state(e, &mut state);

        assert!(result.has_errors());
        assert!(!result.has_output());
    }

    #[test]
    fn parse_pair_with_application_v4_should_fail() {
        let e = "(  a , b,  c)( a)";

        prepare_state!(interner, state);
        let result = expr().parse_with_state(e, &mut state);

        assert!(result.has_errors());
        assert!(!result.has_output());
    }

    #[test]
    fn parse_pair_with_application_v5() {
        let e = "((a, b))(c, d)(e, f, g)";

        prepare_state!(interner, state);
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let RawExpr::Application { exp, args } = result.unwrap().inner else {
            panic!();
        };
        {
            let RawExpr::Application { exp, args } = exp.inner else {
                panic!();
            };
            let RawExpr::Pair { fst, snd } = exp.inner else {
                panic!();
            };
            assert_ident(&fst.inner, "a", &mut state);
            assert_ident(&snd.inner, "b", &mut state);

            assert_eq!(args.len(), 2);
            assert_ident(&args[0].inner, "c", &mut state);
            assert_ident(&args[1].inner, "d", &mut state);
        }
        assert_eq!(args.len(), 3);
        assert_ident(&args[0].inner, "e", &mut state);
        assert_ident(&args[1].inner, "f", &mut state);
        assert_ident(&args[2].inner, "g", &mut state);
    }

    #[test]
    fn parse_pair_with_application_v6() {
        let e = "(( a, b))(  ((c, d))( e, f))";

        prepare_state!(interner, state);
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let RawExpr::Application { exp, args } = result.unwrap().inner else {
            panic!();
        };
        {
            assert_eq!(args.len(), 1);
            let RawExpr::Application { exp, args } = &args[0].inner else {
                panic!();
            };
            let RawExpr::Pair { fst, snd } = &exp.inner else {
                panic!();
            };
            assert_ident(&fst.inner, "c", &mut state);
            assert_ident(&snd.inner, "d", &mut state);

            assert_eq!(args.len(), 2);
            assert_ident(&args[0].inner, "e", &mut state);
            assert_ident(&args[1].inner, "f", &mut state);
        }
        let RawExpr::Pair { fst, snd } = &exp.inner else {
            panic!();
        };
        assert_ident(&fst.inner, "a", &mut state);
        assert_ident(&snd.inner, "b", &mut state);
    }

    #[test]
    fn parse_nested_application_1() {
        let input = "(fun_name(arg1, arg2))(inner_fun(arg3,arg4,arg5))";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        // (fun_name(arg1, arg2)) is the caller
        let RawExpr::Application { exp: outer_exp, args: outer_args } = output.inner else { 
            panic!();
        };
        
        {
            // fun_name is the caller
            let RawExpr::Application { exp: left_exp, args: left_args } = outer_exp.inner else { 
                panic!();
            };
            assert_ident(&left_exp, "fun_name", &mut state);
            assert_ident(&left_args[0], "arg1", &mut state);
            assert_ident(&left_args[1], "arg2", &mut state);
            assert_eq!(left_args.len(), 2);
        }

        // inner_fun is the caller
        assert_eq!(outer_args.len(), 1);
        let RawExpr::Application { exp: right_exp, args: right_args } = &outer_args[0].inner else { 
            panic!();
        };
        
        assert_ident(&right_exp, "inner_fun", &mut state);
        assert_ident(&right_args[0], "arg3", &mut state);
        assert_ident(&right_args[1], "arg4", &mut state);
        assert_ident(&right_args[2], "arg5", &mut state);
        assert_eq!(right_args.len(), 3);
    }

    #[test]
    fn parse_nested_application_2() {
        let input = "fun_name(arg1, arg2)(inner_fun(arg3,arg4,arg5))";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        // fun_name(arg1, arg2) is the caller
        let RawExpr::Application { exp: outer_exp, args: outer_args } = output.inner else { 
            panic!();
        };
        
        {
            // fun_name is the caller
            let RawExpr::Application { exp: left_exp, args: left_args } = outer_exp.inner else { 
                panic!();
            };
            assert_ident(&left_exp, "fun_name", &mut state);
            assert_ident(&left_args[0], "arg1", &mut state);
            assert_ident(&left_args[1], "arg2", &mut state);
            assert_eq!(left_args.len(), 2);
        }

        // inner_fun is the caller
        assert_eq!(outer_args.len(), 1);
        let RawExpr::Application { exp: right_exp, args: right_args } = &outer_args[0].inner else { 
            panic!();
        };
        
        assert_ident(&right_exp, "inner_fun", &mut state);
        assert_ident(&right_args[0], "arg3", &mut state);
        assert_ident(&right_args[1], "arg4", &mut state);
        assert_ident(&right_args[2], "arg5", &mut state);
        assert_eq!(right_args.len(), 3);
    }

    #[test]
    fn parse_left_assoc_application() {
        let input = "fun_name(arg1, arg2)(arg3)";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        let RawExpr::Application { exp: outer_exp, args: outer_args } = output.inner else { 
            panic!();
        };
        
        {
            let RawExpr::Application { exp: inner_exp, args: inner_args } = outer_exp.inner else { 
                panic!();
            };
            assert_ident(&inner_exp, "fun_name", &mut state);
            assert_ident(&inner_args[0], "arg1", &mut state);
            assert_ident(&inner_args[1], "arg2", &mut state);
            assert_eq!(inner_args.len(), 2);
        }

        assert_eq!(outer_args.len(), 1);
        assert_ident(&outer_args[0], "arg3", &mut state);
    }

    #[test]
    fn parse_nested_left_assoc_application() {
        let input = "((fun_name(arg1, arg2)(arg2)))(arg5)(arg4)";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        // apply (arg4)
        let RawExpr::Application { exp: exp4, args: args4 } = output.inner else { 
            panic!();
        };
        assert_eq!(args4.len(), 1);
        assert_ident(&args4[0], "arg4", &mut state);

        // apply (arg5)
        let RawExpr::Application { exp: exp3, args: args3 } = exp4.inner else { 
            panic!();
        };
        assert_eq!(args3.len(), 1);
        assert_ident(&args3[0], "arg5", &mut state);

        // apply (arg2)
        let RawExpr::Application { exp: exp2, args: args2 } = exp3.inner else { 
            panic!();
        };
        assert_eq!(args2.len(), 1);
        assert_ident(&args2[0], "arg2", &mut state);

        // apply (arg1, arg2) to fun_name
        let RawExpr::Application { exp: exp1, args: args1 } = exp2.inner else { 
            panic!();
        };
        assert_ident(&exp1, "fun_name", &mut state);
        assert_ident(&args1[0], "arg1", &mut state);
        assert_ident(&args1[1], "arg2", &mut state);
        assert_eq!(args1.len(), 2);
    }
    #[test_case("Fun(E: Type, n: Nat, Vec(E, n))"      ; "v1")]
    #[test_case("Fun( E:Type,n : Nat, Vec(E, n))"      ; "v2")]
    #[test_case("Fun( E :Type  ,n  :Nat,Vec( E,n) )" ; "v3")]
    #[test_case("Fun( E :  Type  ,  n  :  Nat ,  Vec( E , n ) )" ; "v4")]
    fn parse_expr_pi_type_should_return_ok(input: &str) {
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);
        
        println!("{:#?}", result);

        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        let RawExpr::PiType { args, range } = output.inner else {
            panic!("Expected PiType");
        };

        assert_eq!(args.len(), 2);
        assert_eq!(state.resolve(&args[0].name.unwrap()), "E");
        assert_universe(&args[0].typ, UniId::ZERO);
        assert_eq!(state.resolve(&args[1].name.unwrap()), "n");
        assert_ident(&args[1].typ, "Nat", &mut state);

        let RawExpr::Application { exp, args } = range.inner else {
            panic!("Expected application");
        };
        let RawExpr::Ident(vec) = exp.inner else {
            panic!("Expected ident");
        };
        let RawExpr::Ident(bol) = args[0].inner else {
            panic!("Expected ident");
        };
        let RawExpr::Ident(n) = args[1].inner else {
            panic!("Expected ident");
        };
        assert_eq!(state.resolve(&vec), "Vec");
        assert_eq!(state.resolve(&bol), "E");
        assert_eq!(state.resolve(&n), "n");
    }

    #[test]
    fn parse_data_decl_vec() {
        let inputs = vec![
            "data Vec(E:Type)[Nat] {
                vnil->Vec(E,zero),
                vcons(n:Nat,E,Vec(E,n))->Vec(E,S(n))
            }",
            "data Vec(  E : Type )[ Nat ] {
                vnil -> Vec( E, zero ),
                vcons( n : Nat , E , Vec( E , n ) ) -> Vec( E , S( n ) )
            }"
        ];
        prepare_state!(interner, state);

        inputs
            .iter()
            .for_each(|input| {
                let result = data_decl().parse_with_state(input, &mut state);

                println!("{:?}", result);

                assert!(!result.has_errors());
                assert!(result.has_output());

                let RawItem::Data(DataDecl { name, params, indices, makers }) = &result.unwrap().inner else {
                    panic!("Expected DataDecl");
                };
                assert_eq!(state.resolve(&name), "Vec");
                assert_eq!(params.len(), 1);
                {
                    let FullArg { name, typ } = &params[0].inner;
                    assert_eq!(state.resolve(&name), "E");
                    assert_universe(&typ, UniId::ZERO);
                }
                assert_eq!(indices.len(), 1);
                {
                    assert_ident(&indices[0], "Nat", &mut state);
                }
                assert_eq!(makers.len(), 2);
                {
                    let DataMaker { name, args, range: target } = &makers[0].inner;
                    assert_eq!(state.resolve(&name), "vnil");
                    assert_eq!(args.len(), 0);
                    let RawExpr:: Application { exp, args } = target.clone().unwrap().inner else {
                        panic!("Expected application");
                    };
                    assert_ident(&exp.inner, "Vec", &mut state);
                    assert_eq!(args.len(), 2);
                    assert_ident(&args[0], "E", &mut state);
                    assert_ident(&args[1], "zero", &mut state);
                }
                {
                    let DataMaker { name, args, range: target } = &makers[1].inner;
                    assert_eq!(state.resolve(&name), "vcons");
                    assert_eq!(args.len(), 3);
                    {
                        let AnonArg { name, typ } = &args[0].inner;
                        assert_eq!(state.resolve(&name.unwrap()), "n");
                        assert_ident(&typ, "Nat", &mut state);
                    }
                    {
                        let AnonArg { name, typ } = &args[1].inner;
                        assert_matches!(name, None);
                        assert_ident(&typ, "E", &mut state);
                    }
                    {
                        let AnonArg { name, typ } = &args[2].inner;
                        assert_matches!(name, None);

                        let RawExpr::Application { exp, args } = &typ.inner else {
                            panic!("Expected application");
                        };
                        assert_ident(&exp, "Vec", &mut state);
                        assert_eq!(args.len(), 2);
                        assert_ident(&args[0], "E", &mut state);
                        assert_ident(&args[1], "n", &mut state);
                    }

                    let RawExpr:: Application { exp, args } = target.clone().unwrap().inner else {
                        panic!("Expected application");
                    };
                    assert_ident(&exp.inner, "Vec", &mut state);
                    assert_eq!(args.len(), 2);
                    assert_ident(&args[0], "E", &mut state);
                    {
                        let RawExpr::Application { exp, args } = &args[1].inner else {
                            panic!("Expected application");
                        };
                        assert_ident(&exp, "S", &mut state);
                        assert_eq!(args.len(), 1);
                        assert_ident(&args[0], "n", &mut state);
                    }
                }
            });
    }

    #[test_case("data Empty{}"    ; "v1")]
    #[test_case("data Empty  {}"  ; "v2")]
    #[test_case("data Empty  {  }"; "v3")]
    fn parse_data_empty_type(input: &str) {
        prepare_state!(interner, state);
        let result = data_decl().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());
        let RawItem::Data(DataDecl { name, params, indices, makers }) = result.unwrap().inner else {
            panic!();
        };
        assert_eq!(state.resolve(&name), "Empty");
        assert_eq!(params.len(), 0);
        assert_eq!(params.len(), 0);
        assert_eq!(indices.len(), 0);
        assert_eq!(makers.len(), 0);
    }

    #[test]
    fn parse_data_bool_type() {
        /* The returned type from a data maker (Bool) is inferred iff there are no
           indices. If there are only parameters, they can be inferred, but don't have to be.
           (Example - List(E) it's convenient to see the returned type)
         */
        let input = "data Bool { true , false }";
        prepare_state!(interner, state);
        let result = data_decl().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());
        let RawItem::Data(DataDecl { name, params, indices, makers }) = result.unwrap().inner else {
            panic!();
        };
        assert_eq!(state.resolve(&name), "Bool");
        assert_eq!(params.len(), 0);
        assert_eq!(indices.len(), 0);
        assert_eq!(makers.len(), 2);

        {
            let DataMaker { name, args, range: target } = &makers[0].inner;
            assert_eq!(args.len(), 0);
            assert_eq!(state.resolve(name), "true");
            assert_matches!(target, None);
        }

        {
            let DataMaker { name, args, range: target } = &makers[1].inner;
            assert_eq!(state.resolve(name), "false");
            assert_eq!(args.len(), 0);
            assert_matches!(target, None);
        }
    }

    #[test_case("let x:Nat=zero;"      ; "v1")]
    #[test_case("let x : Nat = zero ;" ; "v2")]
    #[test_case("let x: Nat=  zero ;"  ; "v3")]
    fn parse_let_bind_simple(input: &str) {
        prepare_state!(interner, state);
        let result = let_bind(expr().boxed()).parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let LetDecl { name, typ, def } = result.unwrap().inner;
        assert_eq!(state.resolve(&name), "x");
        assert_ident(&typ.unwrap(), "Nat", &mut state);
        assert_ident(&def, "zero", &mut state);
    }

    #[test]
    fn parse_let_bind_with_expressions() {
        let input = "let ident_name: Fun(Nat, String) = fun_name;";
        prepare_state!(interner, state);
        let result = let_bind(expr().boxed()).parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let LetDecl { name, typ, def } = result.unwrap().inner;
        assert_eq!(state.resolve(&name), "ident_name");

        let RawExpr::PiType { args, range: target } = typ.clone().unwrap().inner else {
            panic!("Expected PiType");
        };
        assert_eq!(args.len(), 1);
        let AnonArg { name, typ } = &args[0].inner;
        assert_matches!(name, None);
        assert_ident(typ, "Nat", &mut state);
        assert_ident(&target, "String", &mut state);

        assert_ident(&def, "fun_name", &mut state);
    }

    #[test]
    fn parse_fun_decl_with_bindings() {
        let inputs = vec![
            "fun add(n:Nat,m:Nat)->Nat{let a=n;let b=m;add(a,b)}",
            "fun add( n : Nat , m : Nat ) -> Nat { let a = n ; let b = m ; add( a , b ) }",
            "fun add(n: Nat, m: Nat) -> Nat {
                let a=n;
                let b=m;
                add(a,b)
            }"
        ];

        for i in inputs {
            prepare_state!(interner, state);
            let result = fun_decl().parse_with_state(i, &mut state);
    
            assert!(!result.has_errors());
            assert!(result.has_output());

            let RawItem::Fun(FunDecl { name, args, range: target, body: def }) = result.unwrap().inner else {
                panic!("Expected Fun");
            };

            assert_eq!(state.resolve(&name), "add");
            assert_eq!(args.len(), 2);
            for (a, n) in args.iter().zip(["n", "m"]) {
                assert_eq!(state.resolve(&a.name), n);
                assert_ident(&a.typ, "Nat", &mut state);
            }

            assert_ident(&target, "Nat", &mut state);

            let RawExpr::Let { bind, exp } = def.inner else {
                panic!();
            };

            {
                let LetDecl { name, typ, def } = bind.inner;
                assert_eq!(state.resolve(&name), "a");
                assert_ident(&def, "n", &mut state);
                assert_matches!(typ, None);
            }

            let RawExpr::Let { bind, exp } = &**exp else {
                panic!();
            };
            {
                let LetDecl { name, typ, def } = &bind.inner;
                assert_eq!(state.resolve(&name), "b");
                assert_ident(&def, "m", &mut state);
                assert_matches!(typ, None);
            }

            let RawExpr::Application { exp, args } = &exp.inner else {
                panic!("Expected appl");
            };
            assert_ident(&exp, "add", &mut state);
            assert_eq!(args.len(), 2);

            for (a, id) in args.iter().zip(["a", "b"]) {
                assert_ident(&a, id, &mut state);
            }
        }
    }

    #[test]
    fn parse_match_empty() {
        let inputs = vec!["match e{}", "match e {}", "match e {   }"];

        for i in inputs {
            prepare_state!(interner, state);
            let result = match_expr(expr().boxed()).parse_with_state(i, &mut state);
    
            assert!(!result.has_errors());
            assert!(result.has_output());

            let RawExpr::Match { target, branches } = result.unwrap().inner else {
                panic!();
            };
            assert_ident(&target, "e", &mut state);
            assert_eq!(branches.len(), 0);
        }
    }

    /*
    data Vec ( E : Type ) [ Nat ] {
        vnil -> Vec ( E, zero ),
        vcons ( n : Nat , E , Vec( E , n ) ) -> Vec ( E , S ( n ) )
    }
    */

    #[test]
    fn parse_match_vec_untyped() {
         let inputs = vec![
            "match vec{vnil=>zero,vcons(n,e,es)=>add(e,sum(n,es))}",
            "match vec {
                vnil() => zero,
                vcons(n, e, es) => add(e,sum(n,es))
            }",
            "match vec {
                vnil() => { zero },
                vcons(n, e, es) => { add(e, sum(n, es)) }
            }",
        ];

        for i in inputs {
            prepare_state!(interner, state);
            let result = match_expr(expr().boxed()).parse_with_state(i, &mut state);
    
            assert!(!result.has_errors());
            assert!(result.has_output());

            let RawExpr::Match { target, branches } = result.unwrap().inner else {
                panic!();
            };
            assert_ident(&target, "vec", &mut state);
            assert_eq!(branches.len(), 2);

            {
                let MatchBranch { name, args, body: val } = &branches[0].inner;
                let Some(val) = val else {
                    panic!();
                };
                assert_eq!(state.resolve(&name), "vnil");
                assert_eq!(args.len(), 0);
                assert_ident(&val, "zero", &mut state);
            }

            {
                let MatchBranch { name, args, body: val } = &branches[1].inner;
                assert_eq!(state.resolve(&name), "vcons");
                assert_eq!(args.len(), 3);
                for (a, n) in args.iter().zip(["n", "e", "es"]) {
                    assert_matches!(a.typ, None); 
                    assert_eq!(state.resolve(&a.name), n);
                }

                let Some(val) = val else {
                    panic!();
                };

                let RawExpr::Application { exp, args } = &**val else {
                    panic!();
                };
                assert_ident(&exp, "add", &mut state);
                assert_eq!(args.len(), 2);

                assert_ident(&args[0], "e", &mut state);

                let RawExpr::Application { exp, args } = &args[1].inner else {
                    panic!();
                };
                assert_ident(&exp, "sum", &mut state);
                assert_eq!(args.len(), 2);
                assert_ident(&args[0], "n", &mut state);
                assert_ident(&args[1], "es", &mut state);
            }
        }
    }

    #[test]
    fn parse_match_vec_typed() {
        let inputs = vec![
            "match vec{vnil=>zero,vcons(n:Nat,e:E,es:Vec(E,n))=>add(e,sum(n,es))}",
            "match vec {
                vnil => zero,
                vcons(n: Nat, e: E, es : Vec(E, n)) => add(e,sum(n,es))
            }",
            "match vec {
                vnil => { zero },
                vcons(n: Nat, e: E, es : Vec(E, n)) => { add(e, sum(n, es)) }
            }",
        ];

        for i in inputs {
            prepare_state!(interner, state);
            let result = match_expr(expr().boxed()).parse_with_state(i, &mut state);
    
            assert!(!result.has_errors());
            assert!(result.has_output());

            let RawExpr::Match { target, branches } = result.unwrap().inner else {
                panic!();
            };
            assert_ident(&target, "vec", &mut state);
            assert_eq!(branches.len(), 2);

            {
                let MatchBranch { name, args, body: val } = &branches[0].inner;
                let Some(val) = val else {
                    panic!();
                };
                assert_eq!(state.resolve(&name), "vnil");
                assert_eq!(args.len(), 0);
                assert_ident(&val, "zero", &mut state);
            }

            {
                let MatchBranch { name, args, body: val } = &branches[1].inner;
                let Some(val) = val else {
                    panic!();
                };

                assert_eq!(state.resolve(&name), "vcons");
                assert_eq!(args.len(), 3);

                let Some(typ) = &args[0].typ else {
                    panic!();
                };
                assert_ident(typ, "Nat", &mut state);
                assert_eq!(state.resolve(&args[0].name), "n");

                let Some(typ) = &args[1].typ else {
                    panic!();
                };
                assert_ident(typ, "E", &mut state);
                assert_eq!(state.resolve(&args[1].name), "e");

                let Some(typ) = &args[2].typ else {
                    panic!();
                };
                assert_eq!(state.resolve(&args[2].name), "es");
                let RawExpr::Application { exp, args } = &typ.inner else {
                    panic!();
                };
                assert_ident(&exp, "Vec", &mut state);
                assert_eq!(args.len(), 2);
                assert_ident(&args[0], "E", &mut state);
                assert_ident(&args[1], "n", &mut state);

                let RawExpr::Application { exp, args } = &**val else {
                    panic!();
                };
                assert_ident(&exp, "add", &mut state);
                assert_eq!(args.len(), 2);

                assert_ident(&args[0], "e", &mut state);

                let RawExpr::Application { exp, args } = &args[1].inner else {
                    panic!();
                };
                assert_ident(&exp, "sum", &mut state);
                assert_eq!(args.len(), 2);
                assert_ident(&args[0], "n", &mut state);
                assert_ident(&args[1], "es", &mut state);
            }
        }
    }

    #[test]
    fn parse_lambda_expr() {
        let inputs = vec![
            "|x:Nat,y:Nat|->Nat{add(x,y)}",
            "| x : Nat , y : Nat | -> Nat { add( x , y ) }",
            "|x: Nat, y: Nat| -> Nat { add(x, y) }",
        ];

        for i in inputs {
            prepare_state!(interner, state);
            let result = lambda_expr(expr().boxed()).parse_with_state(i, &mut state);

            let RawExpr::Lambda { args, range: target, body } = result.unwrap().inner else {
                panic!();
            };
            assert_eq!(args.len(), 2);
            for (a, n) in args.iter().zip(["x", "y"]) {
                assert_eq!(state.resolve(&a.name), n);
                assert_ident(&a.typ, "Nat", &mut state);
            }
            let Some(target) = target else {
                panic!();
            };
            assert_ident(&target, "Nat", &mut state);
            let RawExpr::Application { exp, args } = &body.inner else {
                panic!();
            };
            assert_ident(&exp, "add", &mut state);
            assert_ident(&args[0], "x", &mut state);
            assert_ident(&args[1], "y", &mut state);
        } 
    }

    #[test]
    fn parse_simple_addition() {
        let input = "val + 42";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        let output = result.unwrap();

        let RawExpr::Application { exp, args } = output.inner else {
            panic!();
        };
        assert_ident(exp.as_ref(), "add", &mut state);
        assert_eq!(args.len(), 2);
        assert_ident(&args[0], "val", &mut state);
        assert_num(&args[1], 42, &mut state);
    }

    #[test]
    fn parse_operator_precedence() {
        let input = "a + b * 3";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        let output = result.unwrap();

        let RawExpr::Application { exp, args } = output.inner else {
            panic!();
        };
        assert_ident(exp.as_ref(), "add", &mut state);
        assert_eq!(args.len(), 2);
        assert_ident(&args[0], "a", &mut state);
        
        let RawExpr::Application { exp, args } = &*args[1] else {
            panic!();
        };
        assert_ident(exp.as_ref(), "mul", &mut state);
        assert_eq!(args.len(), 2);
        assert_ident(&args[0], "b", &mut state);
        assert_num(&args[1], 3, &mut state);
    }

    #[test]
    fn parse_parentheses_override_precedence() {
        let input = "(a + b) * 3";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        let output = result.unwrap();

        let RawExpr::Application { exp, args } = output.inner else {
            panic!();
        };
        assert_ident(exp.as_ref(), "mul", &mut state);
        assert_eq!(args.len(), 2);
        assert_num(&args[1], 3, &mut state);
        
        let RawExpr::Application { exp, args } = &*args[0] else {
            panic!();
        };
        assert_ident(exp.as_ref(), "add", &mut state);
        assert_eq!(args.len(), 2);
        assert_ident(&args[0], "a", &mut state);
        assert_ident(&args[1], "b", &mut state);
    }

    #[test]
    fn parse_left_associativity() {
        let input = "1 + 2 + a";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        let output = result.unwrap();

        // Root node applies the second '+'
        let RawExpr::Application { exp, args } = output.inner else {
            panic!();
        };
        assert_ident(exp.as_ref(), "add", &mut state);
        assert_eq!(args.len(), 2);
        assert_ident(&args[1], "a", &mut state);

        let RawExpr::Application { exp, args } = &*args[0] else {
            panic!();
        };
        assert_ident(exp.as_ref(), "add", &mut state);
        assert_eq!(args.len(), 2);
        assert_num(&args[0], 1, &mut state);
        assert_num(&args[1], 2, &mut state);

    }

    #[test_case("Type", UniId::ZERO ; "type_bare")]
    #[test_case("Type(0)", UniId::ZERO ; "type_0")]
    #[test_case("Type(1)", UniId::ONE ; "type_1")]
    #[test_case("Type(10)", UniId::new(10) ; "type_10")]
    fn parse_expr_uni(input: &str, expected_id: UniId) {
        prepare_state!(interner, state);

        let result = expr().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        assert_universe(&output.inner, expected_id);
    }

    #[test]
    fn parse_match_branch_with_never() {
        let input = "match x {
            First => 0,
            Second(n) => never!
        }";
        prepare_state!(interner, state);
        let result = match_expr(expr().boxed()).parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let RawExpr::Match { target, branches } = result.unwrap().inner else {
            panic!("Expected match expr");
        };
        assert_ident(&target, "x", &mut state);
        assert_eq!(branches.len(), 2);

        {
            let MatchBranch { name, args, body } = &branches[0].inner;
            assert_eq!(state.resolve(name), "First");
            assert_eq!(args.len(), 0);
            assert_matches!(body, Some(_));
        }

        {
            let MatchBranch { name, args, body } = &branches[1].inner;
            assert_eq!(state.resolve(name), "Second");
            assert_eq!(args.len(), 1);
            assert_eq!(state.resolve(&args[0].name), "n");
            assert_matches!(body, None);
        }
    }

    #[test]
    fn parse_main_program() {
        let input = "
        let x = 1;
        fun zero(n: Nat) -> Nat { 0 }
        zero(x)
        ";
        prepare_state!(interner, state);
        let result = main_program().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        let output = result.unwrap();

        let RawAst { items: declarations } = output.inner;
        assert_eq!(declarations.len(), 3);

        let RawItem::Let(bind) = &declarations[0].inner else {
            panic!();
        };
        assert_eq!(state.resolve(&bind.name), "x");
        assert_matches!(bind.typ, None);
        assert_num(&bind.def, 1, &mut state);

        let RawItem::Fun(FunDecl { name, args, range: target, body }) = &declarations[1].inner else {
            panic!();
        };
        assert_eq!(state.resolve(&name), "zero");
        assert_eq!(args.len(), 1);
        assert_eq!(state.resolve(&args[0].name), "n");
        assert_ident(&args[0].typ, "Nat", &mut state);
        assert_ident(target, "Nat", &mut state);
        assert_num(&body.inner, 0, &mut state);

        let RawItem::Expr(e) = &declarations[2].inner else {
            panic!();
        };
        let RawExpr::Application { exp, args } = e else {
            panic!();
        };
        assert_ident(&exp, "zero", &mut state);
        assert_eq!(args.len(), 1);
        assert_ident(&args[0], "x", &mut state);
    }

    #[test]
    fn parse_line_comments_are_ignored_in_expressions() {
        let input = "
        
        // first comment
        1 + //inline comment after operator
        2 // inline comment after operand
        ";
        prepare_state!(interner, state);
        let result = expr().padded_by(filler()).parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        let RawExpr::Application { exp, args } = output.inner else {
            panic!("Expected binop application");
        };
        assert_ident(exp.as_ref(), "add", &mut state);
        assert_eq!(args.len(), 2);
        assert_num(&args[0], 1, &mut state);
        assert_num(&args[1], 2, &mut state);
    }

    #[test]
    fn parse_line_comments_are_ignored_in_program() {
        let input = "
        // comment
        let x = 1; // other comment

        // very cool comment about comments
        fun zero(n: Nat) -> Nat {
            // comment inside function comment
            0
        }

        // another greatly humorous comment
        zero(x)
        // comment with no newline";
        prepare_state!(interner, state);
        let result = main_program().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        let RawAst { items: declarations } = output.inner;
        assert_eq!(declarations.len(), 3);
    }

    #[test_case("vec![1]" ; "single_item")]
    #[test_case("vec![1, 2, 3]" ; "multiple_items")]
    #[test_case("vec![  1 ,  2 , 3  ]" ; "whitespace")]
    fn parse_expr_vec_numbers(input: &str) {
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let RawExpr::Vec { items } = result.unwrap().inner else {
            panic!("Expected RawExpr::Vec");
        };

        let expected: &[u64] = if input.contains('2') { &[1, 2, 3] } else { &[1] };
        assert_eq!(items.len(), expected.len());
        for (item, &num) in items.iter().zip(expected) {
            assert_num(&item.inner, num, &mut state);
        }
    }

    #[test_case("list![1]" ; "single_item")]
    #[test_case("list![1, 2, 3]" ; "multiple_items")]
    #[test_case("list![  1 ,  2 , 3  ]" ; "whitespace")]
    fn parse_expr_list_numbers(input: &str) {
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let RawExpr::List { items } = result.unwrap().inner else {
            panic!("Expected RawExpr::List");
        };

        let expected: &[u64] = if input.contains('2') { &[1, 2, 3] } else { &[1] };
        assert_eq!(items.len(), expected.len());
        for (item, &num) in items.iter().zip(expected) {
            assert_num(&item.inner, num, &mut state);
        }
    }

    #[test]
    fn parse_expr_vec_and_list_nested() {
        let input = "vec![list![a, b], list![1 + 2]]";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let RawExpr::Vec { items } = result.unwrap().inner else {
            panic!("Expected RawExpr::Vec");
        };
        assert_eq!(items.len(), 2);

        let RawExpr::List { items: first } = &items[0].inner else {
            panic!("Expected RawExpr::List");
        };
        assert_eq!(first.len(), 2);
        assert_ident(&first[0].inner, "a", &mut state);
        assert_ident(&first[1].inner, "b", &mut state);

        let RawExpr::List { items: second } = &items[1].inner else {
            panic!("Expected RawExpr::List");
        };
        assert_eq!(second.len(), 1);
        let RawExpr::Application { exp, args } = &second[0].inner else {
            panic!("Expected addition application");
        };
        assert_ident(exp.as_ref(), "add", &mut state);
        assert_eq!(args.len(), 2);
        assert_num(&args[0].inner, 1, &mut state);
        assert_num(&args[1].inner, 2, &mut state);
    }

    #[test]
    fn parse_expr_vec_and_list_in_application() {
        let input = "foo(vec![a, b], list![c])";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let RawExpr::Application { exp, args } = result.unwrap().inner else {
            panic!("Expected RawExpr::Application");
        };
        assert_ident(&exp.inner, "foo", &mut state);
        assert_eq!(args.len(), 2);

        let RawExpr::Vec { items: vec_items } = &args[0].inner else {
            panic!("Expected RawExpr::Vec");
        };
        assert_eq!(vec_items.len(), 2);
        assert_ident(&vec_items[0].inner, "a", &mut state);
        assert_ident(&vec_items[1].inner, "b", &mut state);

        let RawExpr::List { items: list_items } = &args[1].inner else {
            panic!("Expected RawExpr::List");
        };
        assert_eq!(list_items.len(), 1);
        assert_ident(&list_items[0].inner, "c", &mut state);
    }

    #[test]
    fn parse_print_lit() {
        let input = "print!(1 + 2)";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        let RawExpr::Print(inner) = result.unwrap().inner else {
            panic!("Expected RawExpr::Print");
        };
        let RawExpr::Application { exp, args } = inner.inner else {
            panic!("Expected addition application inside print!");
        };
        assert_ident(&exp.inner, "add", &mut state);
        assert_eq!(args.len(), 2);
        assert_num(&args[0].inner, 1, &mut state);
        assert_num(&args[1].inner, 2, &mut state);
    }

    #[test_case("do {}" ; "empty")]
    #[test_case("do {   }" ; "whitespace")]
    fn parse_do_empty(input: &str) {
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        let RawExpr::Do { stmts, ret } = result.unwrap().inner else {
            panic!("Expected RawExpr::Do");
        };
        assert!(stmts.is_empty());
        assert!(ret.is_none());
    }

    #[test]
    fn parse_do_trailing_semicolon() {
        let input = "do { print!(42); }";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        let RawExpr::Do { stmts, ret } = result.unwrap().inner else {
            panic!("Expected RawExpr::Do");
        };
        assert!(ret.is_none());
        assert_eq!(stmts.len(), 1);
        let DoStmt::Action(act) = &stmts[0].inner else {
            panic!("Expected DoStmt::Action");
        };
        let RawExpr::Print(printed) = &act.inner else {
            panic!("Expected RawExpr::Print");
        };
        assert_num(&printed.inner, 42, &mut state);
    }

    #[test]
    fn parse_do_bind_and_ret() {
        let input = "do { let x <- read(Nat); pure(Option(Nat), x) }";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        let RawExpr::Do { stmts, ret } = result.unwrap().inner else {
            panic!("Expected RawExpr::Do");
        };
        assert_eq!(stmts.len(), 1);
        let DoStmt::Bind { name, typ, expr } = &stmts[0].inner else {
            panic!("Expected DoStmt::Bind");
        };
        assert_eq!(state.resolve(&name.inner), "x");
        assert!(typ.is_none());
        assert_matches!(&expr.inner, RawExpr::Application { .. });

        let Some(ret_expr) = ret else {
            panic!("Expected return expression");
        };
        assert_matches!(&ret_expr.inner, RawExpr::Application { .. });
    }

    #[test]
    fn parse_do_typed_bind_and_let() {
        let input = "do {
            let x : Option(Nat) <- read(Nat);
            let y : Nat = 5;
            print!(y);
        }";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        let RawExpr::Do { stmts, ret } = result.unwrap().inner else {
            panic!("Expected RawExpr::Do");
        };
        assert!(ret.is_none());
        assert_eq!(stmts.len(), 3);

        let DoStmt::Bind { name, typ, .. } = &stmts[0].inner else {
            panic!("Expected DoStmt::Bind");
        };
        assert_eq!(state.resolve(&name.inner), "x");
        assert!(typ.is_some());

        let DoStmt::Let(let_decl) = &stmts[1].inner else {
            panic!("Expected DoStmt::Let");
        };
        assert_eq!(state.resolve(&let_decl.name.inner), "y");
        assert!(let_decl.typ.is_some());
        assert_num(&let_decl.def.inner, 5, &mut state);

        let DoStmt::Action(act) = &stmts[2].inner else {
            panic!("Expected DoStmt::Action");
        };
        assert_matches!(&act.inner, RawExpr::Print(_));
    }

    #[test]
    fn parse_do_complex_nested_match_program() {
        let input = "do {
            let input <- read(Nat);
            match input {
                none => print!(false),
                some(n) => do {
                    let doubled = add(n, n);
                    print!(doubled);
                }
            }
        }";
        prepare_state!(interner, state);
        let result = expr().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        let RawExpr::Do { stmts, ret } = result.unwrap().inner else {
            panic!("Expected outer RawExpr::Do");
        };
        assert_eq!(stmts.len(), 1);
        assert_matches!(&stmts[0].inner, DoStmt::Bind { .. });

        let Some(ret_expr) = ret else {
            panic!("Expected match as final expression");
        };
        let RawExpr::Match { target, branches } = &ret_expr.inner else {
            panic!("Expected RawExpr::Match");
        };
        assert_ident(&target.inner, "input", &mut state);
        assert_eq!(branches.len(), 2);

        let some_body = branches[1].inner.body.as_ref().unwrap();
        let RawExpr::Do { stmts: inner_stmts, ret: inner_ret } = &some_body.inner else {
            panic!("Expected nested RawExpr::Do");
        };
        assert!(inner_ret.is_none());
        assert_eq!(inner_stmts.len(), 2);
        assert_matches!(&inner_stmts[0].inner, DoStmt::Let(_));
        assert_matches!(&inner_stmts[1].inner, DoStmt::Action(_));
    }

    #[test]
    fn parse_program_with_fun_and_do() {
        let input = "
            fun echo_plus(offset: Nat) -> IO(Unit) {
                do {
                    let a <- read(Nat);
                    let res = offset + 1;
                    print!(a);
                    print!(res);
                }
            }
            let main = echo_plus(5);
            main
        ";
        prepare_state!(interner, state);
        let result = main_program().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        let ast = result.unwrap();
        assert_eq!(ast.items.len(), 3);
        let RawItem::Fun(fun_decl) = &ast.items[0].inner else {
            panic!("Expected RawItem::Fun");
        };
        let RawExpr::Do { stmts, ret } = &fun_decl.body.inner else {
            panic!("Expected RawExpr::Do as fun body");
        };
        assert_eq!(stmts.len(), 4);
        assert!(ret.is_none());
    }

    #[test_case("print!()")]
    #[test_case("do")]
    #[test_case("do { let x <- read(Nat) }")]
    #[test_case("let do = 1;")]
    fn parse_do_and_print_invalid_fails(input: &str) {
        prepare_state!(interner, state);
        let result = decl().parse_with_state(input, &mut state);

        assert!(result.has_errors() || !result.has_output());
    }
}