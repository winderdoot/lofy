# Lofy - making programming with dependent types Fun!

Lofy is a small, dependently typed, functional programming language inspired by Idris and the Pie language.
It's main goal is to make dependent types approachable for someone who does not know a lot about type theory.
The syntax is inspired by Rust.

## Lofy intepreter

The interpreter is written in Rust and lives in the `lofyrs` directory.

### Interactive mode

Run `lofyrs` without arguments from the `lofyrs` directory to start the interactive environment:

```sh
cd lofyrs
cargo run
```

- Automatically loads the standard library (`lofy_lib/std.lofy`).
- Enter definitions or expressions to type-check and evaluate them, printing each expression's value and type.
- Use `Alt+Enter` to insert a newline for multi-line input.
- Type `exit` (or press `Ctrl+C` / `Ctrl+D`) to quit.

### Running a file

Pass a `.lofy` source file to type-check its definitions and evaluate any top-level expressions in order:

```sh
cd lofyrs
cargo run -- lofy_lib/nat_proofs.lofy
```
You can also build a standalone binary with `cargo build --release` and invoke `target/release/lofyrs [FILE]`.

### Running Tests

```sh
cd lofyrs
cargo test
```

----
We provide a simple VSCode syntax highlighting extension in `lofy_highlight/lofy-highlight-0.1.0.vsix`.

## Language Features

- **Cummulative universe hierarchy:** A simple universe hierarchy (`Type`, `Type(1)`, `Type(2)`, ...) keeps the type system consistent.
- **Dependent types:** Dependent function types (`Fun`), and dependent pairs (`Pair`) allow types to depend on values and enable expressing proofs as programs.
- **Inductive type families:** You can declare type families with `data` (e.g. length indexed vector `Vec(E, n)` and propositional equality `Eq(T, x, y)`), with automatic universe inference.
- **Dependent pattern matching:** The `match` keyword lets you eliminate constructors, and refine the surrounding types based on concrete type of a given match arm.  The `never!` keyword let's you explicitly mark unreachable branches.
- **Functions, lambdas and bindings:** You can define named functions (`fun`), anonymous lambdas (`|x: T| { ... }`), and use `let` bindings. Top level definitions do not need to appear before their usage (as long as dependencies are acyclic).
- **Totality and soundness checks:** Inductive data types are checked for strict positivity and recursive functions are verified for structural termination.
- **Tiny Module System:** Programs can be split across multiple files using `import "path/to/file.lofy";`. Definitions are recursively loaded with safeguards against duplicate imports and cyclic dependencies. There are no namespaces so top level symbols all share the same scope.
- **Extra syntax:** There is some syntax sugar: 
    * natural number literals (`0`, `1`, `2`, ...)
    * basic arithmetic (`+`, `*`)
    * pair construction (`(a, b)`)
    * vectors (`vec![1, 2, 3]`)
    * lists (`list![1, 2, 3]`).
- **Simple IO with the IO monad:** Apart from printing evaluated expressions to the console, Lofy allows you to perform very basic io operations using the `IO` type defined in the standard library. Simmilarly to languages like Haskell, `IO` encapsulates side effects in a data structure that is treated specially by the interpreter that performs the side effects.
- **The Lofy standard library (`lofyrs/lofy_lib/`):** Includes many basic data types, functions and proofs that demonstrate what is possible to express in the small language. It is important to note that no actual data type is built into the language. Apart from `Fun`, `Type(i)`, all types are defined in the standard library.
- **Simple error messages:** The `LofyError` data type is used to track all errors and the `ariadne` crate is used to print nice error messages with references to the invalid code.

## Example

```lofy
data Nat { Z, S(n: Nat) }

data Vec(E: Type)[Nat] {
    vnil -> Vec(E, Z),
    vcons(E, n: Nat, Vec(E, n)) -> Vec(E, S(n))
}

fun vhead(E: Type, n: Nat, v: Vec(E, S(n))) -> E {
    match v {
        vnil => never!,
        vcons(e, k, vk) => e
    }
}

vhead(Nat, 2, vec![10, 20, 30]) // prints "10: Nat"
```


