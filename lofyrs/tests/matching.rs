mod common;

use common::{assert_error_variant, empty_span};
use lofyrs::elaborator::context::Ctx;
use lofyrs::errors::{lofy::LofyError, r#type::TypeError, value::ValueError};
use test_case::test_case;

fn setup_ctx() -> Ctx {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx
}

#[test]
fn test_match_branch_pitype_annotation() {
    let mut ctx = setup_ctx();
    let program = "
    data Wrap { wrap(f: Fun(Nat, Nat)) }
    fun apply_zero(w: Wrap) -> Nat {
        match w {
            wrap(f: Fun(Nat, Nat)) => f(Z)
        }
    }
    apply_zero(wrap(|n: Nat| { S(n) }))
    ";
    let out = ctx.eval_str(program).unwrap();
    assert_eq!(out, vec!["1: Nat"]);
}

#[test]
fn test_match_bare_constructor_with_indices() {
    let mut ctx = setup_ctx();
    let program = "
    data IsZero[Nat] {
        is_zero -> IsZero(Z)
    }
    fun absurd(p: IsZero(S(Z))) -> Bool {
        match p {
            is_zero => never!
        }
    }
    fun extract(n: Nat, p: IsZero(n)) -> Nat {
        match p {
            is_zero => n
        }
    }
    extract(Z, is_zero)
    ";
    let out = ctx.eval_str(program).unwrap();
    assert_eq!(out, vec!["0: Nat"]);
}

#[test]
fn test_match_eq_nat_is_impossible() {
    let mut ctx = setup_ctx();
    let program = "
    data EqNat[Nat, Nat] {
        eq_nat(n: Nat) -> EqNat(n, n)
    }
    fun never(n: Nat, p: EqNat(n, S(n))) -> Bool {
        match p {
            eq_nat(k) => never!
        }
    }
    ";
    assert!(ctx.load_str(program).is_ok());
}

#[test_case(
    "
    fun f(n: Nat) -> Nat {
        match n {
            Z => 0
        }
    }
    ",
    TypeError::MissingFamilyConstructor { span: empty_span(), ctr: String::new(), fam: String::new() }
    ; "missing_nat_constructor"
)]
#[test_case(
    "
    fun f(b: Bool) -> Nat {
        match b {
            true => 1
        }
    }
    ",
    TypeError::MissingFamilyConstructor { span: empty_span(), ctr: String::new(), fam: String::new() }
    ; "missing_bool_constructor"
)]
#[test_case(
    "
    fun f(n: Nat) -> Nat {
        match n {
            Z => 0,
            Z => 1,
            S(k) => k
        }
    }
    ",
    TypeError::duplicate_branch(empty_span(), empty_span())
    ; "duplicate_branch"
)]
#[test_case(
    "
    fun f(n: Nat) -> Nat {
        match n {
            true => 0,
            S(k) => k
        }
    }
    ",
    TypeError::ConstructorNotInFamily { span: empty_span(), ctr: String::new(), fam: String::new() }
    ; "constructor_from_wrong_family"
)]
#[test_case(
    "
    fun f(n: Nat) -> Nat {
        match n {
            Nat => 0,
            S(k) => k
        }
    }
    ",
    TypeError::ConstructorNotInFamily { span: empty_span(), ctr: String::new(), fam: String::new() }
    ; "family_name_used_as_branch_constructor"
)]
#[test_case(
    "
    data Never {}
    fun f(e: Never) -> Nat {
        match e {
            Z => 0
        }
    }
    ",
    TypeError::ConstructorNotInFamily { span: empty_span(), ctr: String::new(), fam: String::new() }
    ; "empty_type_with_bogus_branch"
)]
#[test_case(
    "
    let not_a_ctor = 0;
    fun f(n: Nat) -> Nat {
        match n {
            not_a_ctor => 0,
            S(k) => k
        }
    }
    ",
    TypeError::ExpectedConstructor { span: empty_span(), sym: String::new() }
    ; "non_constructor_symbol_in_branch"
)]
#[test_case(
    "
    fun f(n: Nat) -> Nat {
        match n {
            Z => 0,
            S => 1
        }
    }
    ",
    TypeError::invalid_branch_fields(empty_span(), 0, 0)
    ; "too_few_fields_in_branch"
)]
#[test_case(
    "
    fun f(n: Nat) -> Nat {
        match n {
            Z => 0,
            S(a, b) => a
        }
    }
    ",
    TypeError::invalid_branch_fields(empty_span(), 0, 0)
    ; "too_many_fields_in_branch"
)]
#[test_case(
    "
    fun f(n: Nat) -> Nat {
        match n {
            Z => 0,
            S(k: Bool) => 1
        }
    }
    ",
    TypeError::WrongAnnotation { span: empty_span(), expected: String::new() }
    ; "wrong_branch_field_annotation"
)]
#[test_case(
    "
    fun f(n: Nat) -> Nat {
        match n {
            Z => never!,
            S(k) => k
        }
    }
    ",
    TypeError::MissingBranchBody { span: empty_span(), name: String::new() }
    ; "never_on_possible_branch"
)]
#[test_case(
    "
    fun f(n: Nat, v: Vec(Nat, S(n))) -> Nat {
        match v {
            vnil => 0,
            vcons(e, k, vk) => e
        }
    }
    ",
    TypeError::BranchImpossible { span: empty_span(), name: String::new() }
    ; "body_on_impossible_branch"
)]
#[test_case(
    "match Z { Z => 0, S(k) => k }",
    TypeError::missing_type_hint(empty_span())
    ; "top_level_unannotated_match"
)]
#[test_case(
    "let x = match Z { Z => 0, S(k) => k }; x",
    TypeError::missing_type_hint(empty_span())
    ; "let_unannotated_match"
)]
#[test_case(
    "
    fun f(x: Type) -> Nat {
        match x {
            Z => 0
        }
    }
    ",
    ValueError::ExpectedStr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "match_on_universe_target"
)]
#[test_case(
    "
    fun f(g: Fun(Nat, Nat)) -> Nat {
        match g {
            Z => 0
        }
    }
    ",
    ValueError::ExpectedStr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "match_on_pi_target"
)]
#[test_case(
    "
    fun f(A: Type, x: A) -> Nat {
        match x {
            Z => 0
        }
    }
    ",
    ValueError::ExpectedStr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "match_on_type_param_target"
)]
#[test_case(
    "
    data EqNat[Nat, Nat] {
        eq_nat_constr(n: Nat) -> EqNat(n, n)
    }
    fun bad(f: Fun(Nat, Nat), n: Nat, p: EqNat(n, S(f(n)))) -> Bool {
        match p {
            eq_nat_constr(k) => never!
        }
    }
    ",
    TypeError::CannotUnify { span: empty_span(), lhs: String::new(), rhs: String::new() }
    ; "stuck_occurs_under_constructor"
)]
#[test_case(
    "
    data EqNat[Nat, Nat] {
        eq_nat_constr(n: Nat) -> EqNat(n, n)
    }
    fun bad(x: Nat, y: Nat, p: EqNat(Z, add(x, y))) -> Nat {
        match p {
            eq_nat_constr(k) => never!
        }
    }
    ",
    TypeError::CannotUnify { span: empty_span(), lhs: String::new(), rhs: String::new() }
    ; "stuck_rec_fun_cannot_unify"
)]
#[test_case(
    "
    fun f(n: Nat) -> Fun(Nat, Nat) {
        |m: Nat| { n }
    }
    f(Z, Z)
    ",
    TypeError::too_many_arguments(empty_span(), 0)
    ; "rec_fun_too_many_args"
)]
fn match_program_fails(program: &str, expected: impl Into<LofyError>) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();
    let err = ctx
        .eval_str(program)
        .expect_err("Expected program to fail");
    assert_error_variant(err, expected);
}

#[test]
fn test_match_target_bare_constructor() {
    let mut ctx = setup_ctx();
    let outputs = ctx.eval_str("
        let a: Nat = match Z { Z => 42, S(k) => never! };
        let b: Nat = match true { true => 1, false => never! };
        a
        b
    ").unwrap();
    assert_eq!(outputs, vec!["42: Nat", "1: Nat"]);
}

#[test]
fn test_match_target_constructor_app() {
    let mut ctx = setup_ctx();
    let outputs = ctx.eval_str("
        let a: Nat = match 1 { Z => never!, S(k) => 10 };
        let b: Nat = match S(S(Z)) { Z => never!, S(k) => k };
        a
        b
    ").unwrap();
    assert_eq!(outputs, vec!["10: Nat", "1: Nat"]);
}

#[test]
fn test_match_target_neutral_app() {
    let mut ctx = setup_ctx();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();
    ctx.load_str("
        fun apply_match(f: Fun(Nat, Bool), x: Nat) -> Nat {
            let res: Nat = match f(x) {
                true => 1,
                false => 0
            };
            res
        }
        fun eq_to_nat(x: Nat, y: Nat) -> Nat {
            let eq = eq_nat(x, y);
            let res: Nat = match eq {
                true => 1,
                false => 0
            };
            res
        }
    ").unwrap();
    let outputs = ctx.eval_str("
        eq_to_nat(2, 2)
        eq_to_nat(2, 3)
        apply_match(|n: Nat| -> Bool { eq_nat(n, 0) }, 0)
    ").unwrap();
    assert_eq!(outputs, vec!["1: Nat", "0: Nat", "1: Nat"]);
}

#[test]
fn test_occurs_in_multi_arg_rec_fun_unify() {
    let mut ctx = setup_ctx();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();
    ctx.load_str("
        fun vtake_like(E: Type, n: Nat, m: Nat, v: Vec(E, add(n, m))) -> Vec(E, n) {
            match n {
                Z => vnil(E),
                S(k) => match v {
                    vnil => never!,
                    vcons(x, l, xs) => vcons(E, x, k, vtake_like(E, k, m, xs))
                }
            }
        }
    ").unwrap();
    let outputs = ctx.eval_str("
        vtake_like(Nat, 2, 1, vcons(Nat, 10, 2, vcons(Nat, 20, 1, vcons(Nat, 30, 0, vnil(Nat)))))
    ").unwrap();
    assert_eq!(
        outputs,
        vec!["vcons(Nat, 10, 1, vcons(Nat, 20, 0, vnil(Nat))): Vec(Nat, 2)"]
    );
}

#[test]
fn test_match_out_of_order_four_constructors() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();
    ctx.load_str("
        data Quad {
            q0,
            q1(a: Nat),
            q2(a: Nat, b: Nat),
            q3(b: Bool)
        }
        fun eval_quad(q: Quad) -> Nat {
            match q {
                q2(a, b) => a + b,
                q0 => 100,
                q3(b) => match b { false => 20, true => 10 },
                q1(a) => S(a)
            }
        }
    ").unwrap();
    let outputs = ctx.eval_str("
        eval_quad(q0)
        eval_quad(q1(5))
        eval_quad(q2(3, 4))
        eval_quad(q3(true))
        eval_quad(q3(false))
    ").unwrap();
    assert_eq!(
        outputs,
        vec!["100: Nat", "6: Nat", "7: Nat", "10: Nat", "20: Nat"]
    );
}

#[test]
fn test_match_empty_type() {
    let mut ctx = setup_ctx();
    ctx.load_str("
        data Never {}
        fun absurd(T: Type, e: Never) -> T {
            match e {}
        }
    ").unwrap();
}

#[test]
fn test_match_universe_and_disjoint_kind_unification() {
    let mut ctx = setup_ctx();
    ctx.load_str("
        data EqT[Type(2), Type(2)] {
            refl_t(A: Type(2)) -> EqT(A, A)
        }
        fun uni_ne(p: EqT(Type, Type(1))) -> Bool {
            match p { refl_t(A) => never! }
        }
        fun disjoint_uni_pi(p: EqT(Type, Fun(Nat, Nat))) -> Bool {
            match p { refl_t(A) => never! }
        }
        fun disjoint_data_pi(p: EqT(Nat, Fun(Nat, Nat))) -> Bool {
            match p { refl_t(A) => never! }
        }
        fun disjoint_data_uni(p: EqT(Nat, Type)) -> Bool {
            match p { refl_t(A) => never! }
        }
    ").unwrap();
}

#[test]
fn test_match_dependent_constructor_injectivity() {
    let mut ctx = setup_ctx();
    ctx.load_file("lofy_lib/eq.lofy").unwrap();
    ctx.load_str("
        fun vec_inj_head(
            n: Nat, x: Nat, y: Nat,
            xs: Vec(Nat, n), ys: Vec(Nat, n),
            e: Eq(Vec(Nat, S(n)), vcons(Nat, x, n, xs), vcons(Nat, y, n, ys))
        ) -> Eq(Nat, x, y) {
            match e {
                same(v) => same(Nat, x)
            }
        }
        fun vec_inj_tail(
            n: Nat, x: Nat, y: Nat,
            xs: Vec(Nat, n), ys: Vec(Nat, n),
            e: Eq(Vec(Nat, S(n)), vcons(Nat, x, n, xs), vcons(Nat, y, n, ys))
        ) -> Eq(Vec(Nat, n), xs, ys) {
            match e {
                same(v) => same(Vec(Nat, n), xs)
            }
        }
        let NatVecFamily = |k: Nat| { Vec(Nat, k) };
        fun pair_inj_fst(
            n: Nat, m: Nat,
            v: Vec(Nat, n), w: Vec(Nat, m),
            e: Eq(
                Pair(Nat, NatVecFamily),
                pair(Nat, NatVecFamily, n, v),
                pair(Nat, NatVecFamily, m, w)
            )
        ) -> Eq(Nat, n, m) {
            match e {
                same(p) => same(Nat, n)
            }
        }
    ").unwrap();

    let outputs = ctx.eval_str("
        vec_inj_head(1, 5, 5, vec![1], vec![1], same(Vec(Nat, 2), vec![5, 1]))
        vec_inj_tail(1, 5, 5, vec![1], vec![1], same(Vec(Nat, 2), vec![5, 1]))
        pair_inj_fst(1, 1, vec![9], vec![9], same(Pair(Nat, NatVecFamily), pair(Nat, NatVecFamily, 1, vec![9])))
    ").unwrap();
    assert_eq!(
        outputs,
        vec![
            "same(Nat, 5): Eq(Nat, 5, 5)",
            "same(Vec(Nat, 1), vcons(Nat, 1, 0, vnil(Nat))): Eq(Vec(Nat, 1), vcons(Nat, 1, 0, vnil(Nat)), vcons(Nat, 1, 0, vnil(Nat)))",
            "same(Nat, 1): Eq(Nat, 1, 1)",
        ]
    );
}
