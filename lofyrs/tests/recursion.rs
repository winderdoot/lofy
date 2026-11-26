use lofyrs::elaborator::context::Ctx;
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
}",
    true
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
}",
    true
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
}",
    true
    ; "pair arg smaller"
)]
#[test_case(
"fun app(x: Nat, f: Fun(Nat, Nat)) -> Nat {
    f(x)
}

fun loop(x: Nat) -> Nat {
    app(x, loop)
}",
    false
    ; "loop-app inifite rec"
)]
#[test_case(
"fun f(x: Nat) -> Nat {
    f(x)
}",
    false
    ; "just recursive call"
)]
#[test_case(
"fun f(x: Nat) -> Nat {
    let g = f;
    g(x)
}",
    false
    ; "let shadows self-reference"
)]
#[test_case(
"fun f(x: Nat, y: Nat) -> Nat {
    let g = f(x);
    g(y)
}",
    false
    ; "let shadows self partial app"
)]
pub fn recursive_fun_verification(fun: &str, verify: bool) {
    let mut ctx = setup_ctx();
    let res = match ctx.load_str(fun) {
        Ok(_) => true,
        Err(_) => false,
    };
    assert_eq!(res, verify)
}