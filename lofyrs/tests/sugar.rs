use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

const PRELUDE: &str = "data Nat { Z, S(n : Nat) }
                       data Vec(E: Type)[Nat] { vnil -> Vec(E, Z), vcons(E, n: Nat, Vec(E, n)) -> Vec(E, S(n)) }
                       data List(E: Type) { nil, cons(e: E, es: List(E)) -> List(E) }
                       data Bool { true, false }";

#[test_case(
    "vec![0]",
    "vcons(Nat, 0, 0, vnil(Nat)): Vec(Nat, 1)"
    ; "vec_single_nat"
)]
#[test_case(
    "vec![4, 2, 3]",
    "vcons(Nat, 4, 2, vcons(Nat, 2, 1, vcons(Nat, 3, 0, vnil(Nat)))): Vec(Nat, 3)"
    ; "vec_len_3_nat"
)]
#[test_case(
    "vec![true, false]",
    "vcons(Bool, true, 1, vcons(Bool, false, 0, vnil(Bool))): Vec(Bool, 2)"
    ; "vec_bool"
)]
#[test_case(
    "vec![S(0), 2]",
    "vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat))): Vec(Nat, 2)"
    ; "vec_with_expr_items"
)]
#[test_case(
    "let v : Vec(Nat, 2) = vec![1, 2]; v",
    "vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat))): Vec(Nat, 2)"
    ; "let_vec_typechecks"
)]
#[test_case(
    "list![0]",
    "cons(Nat, 0, nil(Nat)): List(Nat)"
    ; "list_single_nat"
)]
#[test_case(
    "list![1, 2, 3]",
    "cons(Nat, 1, cons(Nat, 2, cons(Nat, 3, nil(Nat)))): List(Nat)"
    ; "list_len_3_nat"
)]
#[test_case(
    "list![true, false]",
    "cons(Bool, true, cons(Bool, false, nil(Bool))): List(Bool)"
    ; "list_bool"
)]
#[test_case(
    "let l : List(Nat) = list![1, 2]; l",
    "cons(Nat, 1, cons(Nat, 2, nil(Nat))): List(Nat)"
    ; "let_list_typechecks"
)]
#[test_case(
    "vec![list![1, 2], list![3]]",
    "vcons(List(Nat), cons(Nat, 1, cons(Nat, 2, nil(Nat))), 1, vcons(List(Nat), cons(Nat, 3, nil(Nat)), 0, vnil(List(Nat)))): Vec(List(Nat), 2)"
    ; "vec_of_lists"
)]
#[test_case(
    "list![vec![1], vec![2]]",
    "cons(Vec(Nat, 1), vcons(Nat, 1, 0, vnil(Nat)), cons(Vec(Nat, 1), vcons(Nat, 2, 0, vnil(Nat)), nil(Vec(Nat, 1)))): List(Vec(Nat, 1))"
    ; "list_of_vecs"
)]
pub fn program_output_matches(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_str(PRELUDE).unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], expected);
}

#[test_case(
    "vec![]"
    ; "empty_vec_fails"
)]
#[test_case(
    "list![]"
    ; "empty_list_fails"
)]
#[test_case(
    "vec![1, true]"
    ; "vec_items_type_mismatch"
)]
#[test_case(
    "list![1, true]"
    ; "list_items_type_mismatch"
)]
#[test_case(
    "let v : Vec(Nat, 2) = vec![1]; v"
    ; "let_vec_length_mismatch"
)]
#[test_case(
    "let v : Vec(Bool, 2) = vec![1, 2]; v"
    ; "let_vec_type_mismatch"
)]
#[test_case(
    "let l : List(Bool) = list![1, 2]; l"
    ; "let_list_type_mismatch"
)]
#[test_case(
    "list![vec![1], vec![1, 2]]"
    ; "list_of_vecs_length_mismatch"
)]
pub fn program_fails(prog: &str) {
    let mut ctx = Ctx::default();
    ctx.load_str(PRELUDE).unwrap();
    if let Ok(_) = ctx.eval_str(prog) {
        panic!()
    }
}
