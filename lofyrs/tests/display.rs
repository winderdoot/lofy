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
