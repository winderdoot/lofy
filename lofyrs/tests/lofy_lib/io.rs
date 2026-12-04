use std::{cell::RefCell, collections::VecDeque, rc::Rc};

use itertools::Itertools;
use lofyrs::elaborator::{context::Ctx, io::io_handler::IoHandler};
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