use std::{cell::RefCell, collections::VecDeque, rc::Rc};

use crate::common::{assert_error_variant, empty_span};
use itertools::Itertools;
use lofyrs::{
    elaborator::{context::Ctx, io::io_handler::IoHandler},
    errors::{lofy::LofyError, semantic::SemanticError, r#type::TypeError},
};
use test_case::test_case;


struct IoHandlerMock {
    pub input_res: VecDeque<Option<String>>,
    pub output: Rc<RefCell<Vec<String>>>
}

impl IoHandlerMock {
    fn new(input_res: VecDeque<Option<String>>, output: Rc<RefCell<Vec<String>>>) -> Self {
        Self { input_res, output }
    }
}

impl IoHandler for IoHandlerMock {
    fn read_line(&mut self, prompt: &str) -> Option<String> {
        self.output.borrow_mut().push(prompt.to_string());
        self.input_res.pop_front().unwrap()
    }

    fn write_line(&mut self, line: &str) {
        self.output.borrow_mut().push(line.to_string());
    }
}

fn setup_ctx(input_res: Vec<Option<String>>) -> (Ctx, Rc<RefCell<Vec<String>>>) {
    let output = Rc::new(RefCell::new(Vec::new()));
    let io = IoHandlerMock::new(VecDeque::from(input_res), Rc::clone(&output));
    let mut ctx = Ctx::with_io_handler(Box::new(io));
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();
    (ctx, output)
}

fn check_io_result(
    prog: &str, 
    input_res: Vec<Option<&str>>, 
    expected_std_out: Vec<&str>,
    expected_prog_str: Vec<&str>
) -> bool {
    let input_res = input_res.iter()
                            .map(|x| { if let Some(y) = x { Some(y.to_string()) } else { None } })
                            .collect::<Vec<_>>();
    

    let (mut ctx, output) = setup_ctx(input_res);
    let res = ctx.eval_str(prog).unwrap();
    let std_out = output.borrow().iter().map(|x| { x.clone() }).collect_vec();

    res == expected_prog_str && std_out == expected_std_out
}

pub fn program_output_matches(prog: &str, expected: &str) -> bool {
    let (mut ctx, _) = setup_ctx(vec![]);
    let outputs = ctx.eval_str(prog).unwrap();
    outputs.len() == 1 && outputs[0] == expected
}

#[test_case(
    "IO",
    "IO: Fun(@0: Type, Type(1))"
    ; "io family"
)]
#[test_case(
    "pure",
    "pure: Fun(@0: Type, @1: @0, IO(@0))"
    ; "io pure"
)]
#[test_case(
    "bind",
    "bind: Fun(@0: Type, @1: Type, @2: IO(@0), @3: Fun(@3: @0, IO(@1)), IO(@1))"
    ; "io bind"
)]
#[test_case(
    "read",
    "read: Fun(@0: Type, IO(Option(@0)))"
    ; "io read"
)]
#[test_case(
    "print",
    "print: Fun(@0: Type, @1: @0, IO(Unit))"
    ; "io print"
)]
pub fn type_test(prog: &str, expected: &str) {
    assert!(program_output_matches(prog, expected))
}

#[test_case(
    "pure(Nat, 42)",
    vec![],
    vec![],
    vec!["42: Nat"]
    ; "pure no output"
)]
#[test_case(
    "pure(Unit, unit)",
    vec![],
    vec![],
    vec![]
    ; "pure unit"
)]
#[test_case(
    "print(Nat, 42)",
    vec![],
    vec!["42"],
    vec![]
    ; "print"
)]
#[test_case(
    "print!(42)",
    vec![],
    vec!["42"],
    vec![]
    ; "print! sugar"
)]
#[test_case(
    "read(Nat)",
    vec![Some("42")],
    vec!["Nat>> "],
    vec!["some(Nat, 42): Option(Nat)"]
    ; "read"
)]
#[test_case(
    "let x = read(Nat);",
    vec![],
    vec![],
    vec![]
    ; "read monad lazy"
)]
#[test_case(
    "bind(Nat, Nat, pure(Nat, 1), |x: Nat| { pure(Nat, S(x)) })",
    vec![],
    vec![],
    vec!["2: Nat"]
    ; "manual bind"
)]
#[test_case(
    "do {
        let input <- read(Nat);
        let act : IO(Unit) = match input {
            none => print!(false),
            some(n) => do {
                let doubled = add(n, n);
                print!(doubled);
            }
        };
        act
    }",
    vec![Some("21")],
    vec!["Nat>> ", "42"],
    vec![]
    ; "do block"
)]
#[test_case(
    "let a = print!(1); do { a; a; }",
    vec![],
    vec!["1", "1"],
    vec![]
    ; "reusable print"
)]
#[test_case(
    "fun say(n: Nat) -> IO(Unit) { print!(n) } do { say(1); say(2); }",
    vec![],
    vec!["1", "2"],
    vec![]
    ; "function return print"
)]
#[test_case(
    "print!(42) read(Nat) print!(|x: Nat| { x })",
    vec![Some("3")],
    vec!["42", "Nat>> ", "|@0| { @0 }"],
    vec!["some(Nat, 3): Option(Nat)"]
    ; "multiple top level"
)]
pub fn io_output_test(
    prog: &str, 
    input_res: Vec<Option<&str>>, 
    expected_std_out: Vec<&str>,
    expected_prog_str: Vec<&str>
) {
    assert!(check_io_result(prog, input_res, expected_std_out, expected_prog_str))
}

#[test_case(
    "read(Nat)",
    vec![Some("add(2, 3)")],
    vec!["Nat>> "],
    vec!["some(Nat, 5): Option(Nat)"]
    ; "read_compound_expr"
)]
#[test_case(
    "let k = 10; read(Nat)",
    vec![Some("S(k)")],
    vec!["Nat>> "],
    vec!["some(Nat, 11): Option(Nat)"]
    ; "read_references_top_level_def"
)]
#[test_case(
    "read(Vec(Nat, 2))",
    vec![Some("vec![1, 2]")],
    vec!["Vec(Nat, 2)>> "],
    vec!["some(Vec(Nat, 2), vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat)))): Option(Vec(Nat, 2))"]
    ; "read_dependent_vec_valid"
)]
#[test_case(
    "read(Vec(Nat, 2))",
    vec![Some("vec![1]")],
    vec!["Vec(Nat, 2)>> "],
    vec!["none(Vec(Nat, 2)): Option(Vec(Nat, 2))"]
    ; "read_dependent_vec_wrong_len"
)]
#[test_case(
    "read(Pair(Nat, |n: Nat| { Vec(Nat, n) }))",
    vec![Some("(2, vec![1, 2])")],
    vec!["Pair(Nat, |@0| { Vec(Nat, @0) })>> "],
    vec!["some(Pair(Nat, |@0| { Vec(Nat, @0) }), pair(Nat, |@0| { Vec(Nat, @0) }, 2, vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat))))): Option(Pair(Nat, |@0| { Vec(Nat, @0) }))"]
    ; "read_dependent_pair_valid"
)]
#[test_case(
    "read(Nat)",
    vec![Some("true")],
    vec!["Nat>> "],
    vec!["none(Nat): Option(Nat)"]
    ; "read_wrong_type"
)]
#[test_case(
    "read(Nat)",
    vec![Some("@@@")],
    vec!["Nat>> "],
    vec!["none(Nat): Option(Nat)"]
    ; "read_parse_error"
)]
#[test_case(
    "read(Nat)",
    vec![Some("")],
    vec!["Nat>> "],
    vec!["none(Nat): Option(Nat)"]
    ; "read_empty_string"
)]
#[test_case(
    "read(Nat)",
    vec![Some("let x = 1;")],
    vec!["Nat>> "],
    vec!["none(Nat): Option(Nat)"]
    ; "read_non_expr_item"
)]
#[test_case(
    "read(Nat)",
    vec![Some("1 2")],
    vec!["Nat>> "],
    vec!["none(Nat): Option(Nat)"]
    ; "read_multiple_items"
)]
#[test_case(
    "read(Nat)",
    vec![None],
    vec!["Nat>> "],
    vec!["none(Nat): Option(Nat)"]
    ; "read_eof"
)]
pub fn read_io_test(
    prog: &str,
    input_res: Vec<Option<&str>>,
    expected_std_out: Vec<&str>,
    expected_prog_str: Vec<&str>,
) {
    assert!(check_io_result(prog, input_res, expected_std_out, expected_prog_str))
}

#[test_case(
    "do {}",
    vec![],
    vec![],
    vec![]
    ; "empty_do"
)]
#[test_case(
    "do { pure(Nat, 7) }",
    vec![],
    vec![],
    vec!["7: Nat"]
    ; "single_return_do"
)]
#[test_case(
    "do { print!(1); }",
    vec![],
    vec!["1"],
    vec![]
    ; "trailing_semicolon_do"
)]
#[test_case(
    "do { print!(1); print!(2); print!(3); }",
    vec![],
    vec!["1", "2", "3"],
    vec![]
    ; "multiple_actions_order"
)]
#[test_case(
    "do { let x <- pure(Nat, 3); pure(Nat, S(x)) }",
    vec![],
    vec![],
    vec!["4: Nat"]
    ; "bind_unannotated"
)]
#[test_case(
    "do { let x : Nat <- pure(Nat, 3); pure(Nat, S(x)) }",
    vec![],
    vec![],
    vec!["4: Nat"]
    ; "bind_annotated"
)]
#[test_case(
    "do { let x = 2; let y : Nat = S(x); print!(y); pure(Nat, y) }",
    vec![],
    vec!["3"],
    vec!["3: Nat"]
    ; "pure_let_in_do"
)]
#[test_case(
    "do { let n = 2; let v : Vec(Nat, n) = vec![1, 2]; pure(Vec(Nat, n), v) }",
    vec![],
    vec![],
    vec!["vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat))): Vec(Nat, 2)"]
    ; "pure_let_definitional_equality_in_do"
)]
#[test_case(
    "do {
        let input <- read(Nat);
        let act : IO(Unit) = match input {
            none => print!(false),
            some(n) => do {
                let doubled = add(n, n);
                print!(doubled);
            }
        };
        act
    }",
    vec![Some("true")],
    vec!["Nat>> ", "false"],
    vec![]
    ; "do_read_match_none_branch"
)]
#[test_case(
    "let x = 99;
    do {
        let x <- pure(Nat, 1);
        let x <- pure(Nat, S(x));
        pure(Nat, x)
    }
    x",
    vec![],
    vec![],
    vec!["2: Nat", "99: Nat"]
    ; "shadowing_inside_do_preserves_outer"
)]
#[test_case(
    "(|base: Nat| {
        do {
            let x <- pure(Nat, 3);
            let sum = add(base, x);
            print!(sum);
            pure(Nat, sum)
        }
    })(10)",
    vec![],
    vec!["13"],
    vec!["13: Nat"]
    ; "do_inside_lambda_with_outer_param"
)]
#[test_case(
    "let MyIO = IO(Nat);
    let a : MyIO = pure(Nat, 5);
    do {
        let x <- a;
        pure(Nat, S(x))
    }",
    vec![],
    vec![],
    vec!["6: Nat"]
    ; "type_alias_reducing_to_io"
)]
#[test_case(
    "fun zeros(n: Nat) -> Vec(Nat, n) {
        match n {
            Z => vnil(Nat),
            S(k) => vcons(Nat, 0, k, zeros(k))
        }
    }
    do {
        let n <- pure(Nat, 2);
        pure(Pair(Nat, |k: Nat| { Vec(Nat, k) }), (n, zeros(n)))
    }",
    vec![],
    vec![],
    vec!["pair(Nat, |@0| { Vec(Nat, @0) }, 2, vcons(Nat, 0, 1, vcons(Nat, 0, 0, vnil(Nat)))): Pair(Nat, |@0| { Vec(Nat, @0) })"]
    ; "return_dependent_vec_via_pair"
)]
#[test_case(
    "fun zeros(n: Nat) -> Vec(Nat, n) {
        match n {
            Z => vnil(Nat),
            S(k) => vcons(Nat, 0, k, zeros(k))
        }
    }
    do {
        let n <- pure(Nat, 3);
        pure(Fun(n: Nat, Vec(Nat, n)), |n: Nat| { zeros(n) })
    }",
    vec![],
    vec![],
    vec!["|@0| { zeros(@0) }: Fun(@0: Nat, Vec(Nat, @0))"]
    ; "shadowed_binder_in_return_pi_type_does_not_escape"
)]
#[test_case(
    "let main : IO(Unit) = do {
        let input <- read(Nat);
        match input {
            none => print!(false),
            some(n) => print!(n)
        }
    };
    main",
    vec![Some("42")],
    vec!["Nat>> ", "42"],
    vec![]
    ; "do_check_some_branch"
)]
#[test_case(
    "let main : IO(Unit) = do {
        let input <- read(Nat);
        match input {
            none => print!(false),
            some(n) => print!(n)
        }
    };
    main",
    vec![Some("sdjflksdjflksd")],
    vec!["Nat>> ", "false"],
    vec![]
    ; "do_check_none_branch"
)]
pub fn do_notation_test(
    prog: &str,
    input_res: Vec<Option<&str>>,
    expected_std_out: Vec<&str>,
    expected_prog_str: Vec<&str>,
) {
    assert!(check_io_result(prog, input_res, expected_std_out, expected_prog_str))
}

#[test_case(
    "do { 42 }",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "non_io_final_expr"
)]
#[test_case(
    "do { let x <- 42; pure(Nat, x) }",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "non_io_bind_rhs"
)]
#[test_case(
    "do { 42; print!(1); }",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "non_io_action"
)]
#[test_case(
    "do { let x : Bool <- pure(Nat, 1); print!(x); }",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "wrong_bind_annotation_pure"
)]
#[test_case(
    "do { let x : Bool <- read(Nat); print!(x); }",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "wrong_bind_annotation_read"
)]
#[test_case(
    "do { let x : 0 <- pure(Nat, 1); print!(x); }",
    TypeError::expected_type(empty_span())
    ; "non_type_bind_annotation"
)]
#[test_case(
    "print!(Nat)",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "print_type0_universe_error"
)]
#[test_case(
    "print!(Type)",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "print_type1_universe_error"
)]
#[test_case(
    "IO(Type)",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "io_universe_violation"
)]
#[test_case(
    "fun zeros(n: Nat) -> Vec(Nat, n) {
        match n {
            Z => vnil(Nat),
            S(k) => vcons(Nat, 0, k, zeros(k))
        }
    }
    do {
        let n <- pure(Nat, 3);
        pure(Vec(Nat, n), zeros(n))
    }",
    TypeError::DoEscape { span: empty_span(), name: String::new() }
    ; "do_escape_direct_indexed_type"
)]
#[test_case(
    "fun zeros(n: Nat) -> Vec(Nat, n) {
        match n {
            Z => vnil(Nat),
            S(k) => vcons(Nat, 0, k, zeros(k))
        }
    }
    do {
        let n <- pure(Nat, 3);
        pure(Fun(k: Nat, Vec(Nat, n)), |k: Nat| { zeros(n) })
    }",
    TypeError::DoEscape { span: empty_span(), name: String::new() }
    ; "do_escape_in_pi_type_range"
)]
#[test_case(
    "fun zeros(n: Nat) -> Vec(Nat, n) {
        match n {
            Z => vnil(Nat),
            S(k) => vcons(Nat, 0, k, zeros(k))
        }
    }
    do {
        let n <- pure(Nat, 3);
        pure(Pair(Nat, |k: Nat| { Vec(Nat, n) }), (0, zeros(n)))
    }",
    TypeError::DoEscape { span: empty_span(), name: String::new() }
    ; "do_escape_in_pair_lambda"
)]
#[test_case(
    "fun zeros(n: Nat) -> Vec(Nat, n) {
        match n {
            Z => vnil(Nat),
            S(k) => vcons(Nat, 0, k, zeros(k))
        }
    }
    do {
        let n <- pure(Nat, 3);
        let m <- pure(Nat, 1);
        pure(Vec(Nat, n), zeros(n))
    }",
    TypeError::DoEscape { span: empty_span(), name: String::new() }
    ; "do_escape_across_multiple_binds"
)]
#[test_case(
    "let a = do { let x <- pure(Nat, 1); pure(Nat, x) }; x",
    SemanticError::UndefinedSymbol { symbol: String::new(), use_at: None }
    ; "bound_var_used_outside_do"
)]
#[test_case(
    "do { let Z <- pure(Nat, 0); pure(Nat, Z) }",
    SemanticError::GlobalShadowing { symbol: String::new(), shadowed_at: None }
    ; "shadowing_global_in_do_bind"
)]
#[test_case(
    "let x: Nat = do { 42 };",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "do_check_needs_io"
)]
#[test_case(
    "let x: Nat = do { print(Nat, 42); };",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "do_check_wrong_io_type"
)]
pub fn io_fails_test(prog: &str, expected: impl Into<LofyError>) {
    let (mut ctx, _) = setup_ctx(vec![]);
    let err = ctx
        .eval_str(prog)
        .expect_err("Expected IO program to fail");
    assert_error_variant(err, expected);
}