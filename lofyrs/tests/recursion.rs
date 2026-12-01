mod common;

use common::{assert_error_variant, empty_span};
use lofyrs::{elaborator::context::Ctx, errors::recursion::RecursionError};
use test_case::test_case;

fn setup_ctx() -> Ctx {
    let mut ctx = Ctx::default();
    let program = "
    data Nat { Z, S(n: Nat) }
    data Bool { true, false }
    data Vec(E: Type)[Nat] {
        vnil -> Vec(E, Z),
        vcons(E, n: Nat, Vec(E, n)) -> Vec(E, S(n))
    }
    data Pair(X: Type, f: Fun(X, Type)) { 
        pair(x: X, f(x)) 
    }
    data WeirdStruct {
        ws,
        fn(Fun(Nat, WeirdStruct))
    }";
    ctx.load_str(program).unwrap();
    ctx
}

#[test_case(
"fun add(n: Nat, m: Nat) -> Nat {
    match n {
        Z => m,
        S(k) => S(add(k, m))
    }
}

fun vcat(
    E: Type,
    n: Nat, m: Nat,
    vn: Vec(E, n), vm: Vec(E, m)
) -> Vec(E, n + m) {
    match vn {
        vnil => vm,
        // Optionally: 
        // vcons(e: E, k: Nat, vk: Vec(E, k))
        vcons(e, k, vk) => {
            let vk_add_m = vcat(E, k, m, vk, vm);
            vcons(E, e, k + m, vk_add_m)
        }
    }
}"
    ; "vcat"
)]
#[test_case(
"fun ack(n: Nat, m: Nat) -> Nat {
    match n {
        Z => S(m),
        S(k) => {
            match m {
                Z => ack(k, 1),
                S(l) => {
                    let tmp = ack(S(k), l);
                    ack(k, tmp)
                }
            }
        }
    }
}"
    ; "ackermann"
)]
#[test_case(
"fun f(p: Pair(Nat, |x: Nat| {Nat})) -> Nat {
    match p {
        pair(a, b) => {
            match a {
                Z => Z,
                S(k) => f((k, b))
            }
        }
    }
}"
    ; "pair arg smaller"
)]
#[test_case(
"fun g(w: WeirdStruct) -> Nat {
    match w {
        ws => 0,
        fn(f) => g(f(0))
    }
}"
    ; "strict positivity guarantees termination"
)]
#[test_case(
"fun swap_dec(n: Nat, m: Nat) -> Nat {
    match n {
        Z => m,
        S(k) => swap_dec(m, k)
    }
}"
    ; "argument permutation with decrease"
)]
#[test_case(
"fun half(n: Nat) -> Nat {
    match n {
        Z => Z,
        S(k) => match k {
            Z => Z,
            S(j) => S(half(j))
        }
    }
}"
    ; "multi-step destructuring"
)]
#[test_case(
"data CurriedWS {
    cws,
    cfn(Fun(Nat, Nat, CurriedWS))
}

fun g(w: CurriedWS) -> Nat {
    match w {
        cws => 0,
        cfn(f) => g(f(0, 1))
    }
}"
    ; "strict positivity multi-arg application"
)]
pub fn recursive_fun_accepts(fun: &str) {
    let mut ctx = setup_ctx();
    ctx.load_str(fun)
        .unwrap_or_else(|err| panic!("Expected recursive function to be accepted, got: {err:?}"));
}

#[test_case(
"fun app(x: Nat, f: Fun(Nat, Nat)) -> Nat {
    f(x)
}

fun loop(x: Nat) -> Nat {
    app(x, loop)
}",
    RecursionError::invalid_use(empty_span())
    ; "loop-app inifite rec"
)]
#[test_case(
"fun f(x: Nat) -> Nat {
    f(x)
}",
    RecursionError::verification_fail(empty_span())
    ; "just recursive call"
)]
#[test_case(
"fun f(x: Nat) -> Nat {
    let g = f;
    g(x)
}",
    RecursionError::invalid_use(empty_span())
    ; "let shadows self-reference"
)]
#[test_case(
"fun f(x: Nat, y: Nat) -> Nat {
    let g = f(x);
    g(y)
}",
    RecursionError::invalid_use(empty_span())
    ; "let shadows self partial app"
)]
#[test_case(
"
fun h(w: WeirdStruct) -> WeirdStruct {
    match w {
        ws => ws,
        fn(f) => fn(f)
    }
} 

fun g(w: WeirdStruct) -> Nat {
    match w {
        ws => 0,
        fn(f) => g(h(f(0)))
    }
}",
    RecursionError::verification_fail(empty_span())
    ; "addtional application on strict positivity"
)]
#[test_case(
"fun g(w: WeirdStruct, k: Fun(Nat, WeirdStruct)) -> Nat {
    match w {
        ws => 0,
        fn(f) => g(k(0), k)
    }
}",
    RecursionError::verification_fail(empty_span())
    ; "strict positivity recursion unrelated function application 1"
)]
#[test_case(
"fun g(w: WeirdStruct, op: Fun(WeirdStruct, WeirdStruct)) -> Nat {
    match w {
        ws => 0,
        fn(f) => g(op(f(0)), op)
    }
}",
    RecursionError::verification_fail(empty_span())
    ; "strict positivity recursion unrelated function application 2"
)]
#[test_case(
"fun g(w: WeirdStruct) -> Nat {
    match w {
        ws => 0,
        fn(f) => g(fn(|n: Nat| { f(S(n)) }))
    }
}",
    RecursionError::verification_fail(empty_span())
    ; "strict positivity recursion lambda to try infinite recursion"
)]
#[test_case(
"data CurriedWS {
    cws,
    cfn(Fun(Nat, Nat, CurriedWS))
}

fun g(w: CurriedWS, h: Fun(Nat, CurriedWS)) -> Nat {
    match w {
        cws => 0,
        cfn(f) => g(h(0), f(0))
    }
}",
    RecursionError::verification_fail(empty_span())
    ; "strict positivity recursion partial app"
)]
#[test_case(
"data WrapFn {
    wrap_fn(Fun(Nat, Nat))
}

fun g(n: Nat, w: WrapFn) -> Nat {
    match w {
        wrap_fn(f) => g(f(n), w)
    }
}",
    RecursionError::verification_fail(empty_span())
    ; "strict positivity recursion wrapped function"
)]
#[test_case(
"fun g(w: WeirdStruct, b: Bool) -> Nat {
    match w {
        ws => 0,
        fn(f) => g(match b { true => f(0), false => w }, b)
    }
}",
    RecursionError::verification_fail(empty_span())
    ; "strict positivity recursion stucked match"
)]
#[test_case(
"fun swap(x: Nat, y: Nat) -> Nat {
    swap(y, x)
}",
    RecursionError::verification_fail(empty_span())
    ; "argument swap without decrease"
)]
#[test_case(
"fun stay(n: Nat) -> Nat {
    match n {
        Z => Z,
        S(k) => stay(S(k))
    }
}",
    RecursionError::verification_fail(empty_span())
    ; "non-decreasing branch"
)]
#[test_case(
"fun grow(n: Nat) -> Nat {
    match n {
        Z => Z,
        S(k) => grow(S(S(k)))
    }
}",
    RecursionError::verification_fail(empty_span())
    ; "growing branch"
)]
#[test_case(
"fun id_self(n: Nat) -> Fun(Nat, Nat) {
    id_self
}",
    RecursionError::invalid_use(empty_span())
    ; "self-reference returned directly"
)]
#[test_case(
"data WrapFun {
    wrap_fun(Fun(Nat, Nat))
}

fun bad_wrap(n: Nat) -> WrapFun {
    wrap_fun(bad_wrap)
}",
    RecursionError::invalid_use(empty_span())
    ; "self-reference passed to constructor"
)]
#[test_case(
"fun partial_self(n: Nat, m: Nat) -> Fun(Nat, Nat) {
    match n {
        Z => |x: Nat| { x },
        S(k) => partial_self(k)
    }
}",
    RecursionError::invalid_use(empty_span())
    ; "direct partial self-application"
)]
pub fn recursive_fun_rejects(fun: &str, expected: RecursionError) {
    let mut ctx = setup_ctx();
    let err = ctx
        .load_str(fun)
        .expect_err("Expected recursive function to be rejected");
    assert_error_variant(err, expected);
}