use lofyrs::elaborator::context::Ctx;

fn setup_ctx() -> Ctx {
    let mut ctx = Ctx::default();
    let program = "
    data Nat { Z, S(n: Nat) }
    data Bool { true, false }
    data Vec(E: Type)[Nat] {
        vnil -> Vec(E, Z),
        vcons(E, n: Nat, Vec(E, n)) -> Vec(E, S(n))
    }";
    ctx.load_str(program).unwrap();
    ctx
}


#[test]
fn test_rec_lambda_display_hides_self_ind() {
    let mut ctx = setup_ctx();
    let out = ctx
        .eval_str(
            "
            fun red(n: Nat) -> Nat { match n { Z => Z, S(k) => red(k) } }
            red
            ",
        )
        .unwrap();
    assert_eq!(
        out,
        vec!["|@0| { match @0 { Z => Z, S(@1) => self(@1)} }: Fun(@0: Nat, Nat)"]
    );
}

#[test]
fn test_rec_lambda_display_hides_self_ind_2() {
    let mut ctx = setup_ctx();
    let out = ctx
        .eval_str(
            "
            fun add_right(n: Nat, m: Nat) -> Nat {
                match m {
                    Z => n,
                    S(k) => S(add_right(n, k))
                }
            }
            add_right
            ",
        )
        .unwrap();
    assert_eq!(
        out,
        vec!["|@0, @1| { match @1 { Z => @0, S(@2) => S(self(@0, @2))} }: Fun(@0: Nat, @1: Nat, Nat)"]
    );
}

#[test]
fn test_rec_lambda_nested_match_display() {
    let mut ctx = setup_ctx();
    let out = ctx
        .eval_str(
            "
            fun half_like(n: Nat) -> Nat {
                match n {
                    Z => Z,
                    S(k) => match k {
                        Z => Z,
                        S(j) => S(half_like(j))
                    }
                }
            }
            half_like
            ",
        )
        .unwrap();
    assert_eq!(
        out,
        vec!["|@0| { match @0 { Z => Z, S(@1) => match @1 { Z => Z, S(@2) => S(self(@2))}} }: Fun(@0: Nat, Nat)"]
    );
}

#[test]
fn test_peano_add_display() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();
    let out = ctx.eval_str("add").unwrap();
    assert_eq!(
        out,
        vec!["|@0, @1| { match @0 { Z => @1, S(@2) => S(self(@2, @1))} }: Fun(@0: Nat, @1: Nat, Nat)"]
    );
}

#[test]
fn test_stuck_add_lambda_display_and_reduction() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();

    let out = ctx.eval_str("let f = |x: Nat| -> Nat { x + 1 }; f").unwrap();
    assert_eq!(out, vec!["|@0| { add(@0, S(Z)) }: Fun(@0: Nat, Nat)"]);

    let out = ctx.eval_str("|x: Nat| -> Nat { 1 + x }").unwrap();
    assert_eq!(out, vec!["|@0| { S(@0) }: Fun(@0: Nat, Nat)"]);

    let out = ctx.eval_str("|x: Nat| -> Nat { S(x) + 1 }").unwrap();
    assert_eq!(out, vec!["|@0| { S(add(@0, S(Z))) }: Fun(@0: Nat, Nat)"]);
}

#[test]
fn test_rec_lambda_partial_application_guarded() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();

    let out = ctx.eval_str("|x: Nat| -> Fun(Nat, Nat) { add(x) }").unwrap();
    assert_eq!(
        out,
        vec!["|@0| { |@1| { add(@0, @1) } }: Fun(@0: Nat, @1: Nat, Nat)"]
    );

    let out = ctx.eval_str("add(1)").unwrap();
    assert_eq!(out, vec!["|@0| { S(@0) }: Fun(@0: Nat, Nat)"]);

    let out = ctx.eval_str("let g = add(1); g(2)").unwrap();
    assert_eq!(out, vec!["S(S(S(Z))): Nat"]);

    let out = ctx.eval_str("|x: Nat| -> Nat { let g = add(x); g(1) }").unwrap();
    assert_eq!(out, vec!["|@0| { add(@0, S(Z)) }: Fun(@0: Nat, Nat)"]);
}

#[test]
fn test_peano_mul_display_and_eval() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();

    let out = ctx.eval_str("mul").unwrap();
    assert_eq!(
        out,
        vec!["|@0, @1| { match @0 { Z => Z, S(@2) => add(@1, self(@2, @1))} }: Fun(@0: Nat, @1: Nat, Nat)"]
    );

    let out = ctx.eval_str("3 * 2").unwrap();
    assert_eq!(out, vec!["S(S(S(S(S(S(Z)))))): Nat"]);
}

#[test]
fn test_rec_lambda_constructor_wrapping_match_no_overflow() {
    let mut ctx = setup_ctx();
    let out = ctx
        .eval_str(
            "
            fun w(n: Nat) -> Nat {
                S(match n { Z => Z, S(k) => w(k) })
            }
            |x: Nat| -> Nat { w(x) }
            ",
        )
        .unwrap();
    assert_eq!(out, vec!["|@0| { w(@0) }: Fun(@0: Nat, Nat)"]);
}

#[test]
fn test_rec_lambda_nested_stuck_match_after_outer_step() {
    let mut ctx = setup_ctx();
    let out = ctx
        .eval_str(
            "
            fun half_like(n: Nat) -> Nat {
                match n {
                    Z => Z,
                    S(k) => match k {
                        Z => Z,
                        S(j) => S(half_like(j))
                    }
                }
            }
            |x: Nat| -> Nat { half_like(S(x)) }
            ",
        )
        .unwrap();
    assert_eq!(out, vec!["|@0| { half_like(S(@0)) }: Fun(@0: Nat, Nat)"]);
}

#[test]
fn test_rec_fun_shadowed_param_display() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();

    let out = ctx
        .eval_str("let add_one = |x: Nat| -> Nat { x + 1 }; |add: Nat| -> Nat { add_one(add) }")
        .unwrap();
    assert_eq!(out, vec!["|@0| { add(@0, S(Z)) }: Fun(@0: Nat, Nat)"]);
}
