# Elaborator module

## Short summary

The elaborator is the core of the language implementation.
Elaboration is the process of transforming nodes of the raw syntax tree produced by the
[parser](crate::parser):

```rust
pub enum RawItem {
    Data(DataDecl),
    Fun(FunDecl),
    Let(LetDecl),
    Expr(Expr)
}

pub struct RawAst {
    pub items: Vec<Spanned<RawItem>>,
}
```

and transforming each of them into a simplified, type checked node of the core AST and saving them as
verified definitions.

## Expressions and values 

As a functional language, Lofy is all about building up and simplifying expressions.
Each program is just a list of expressions that need to be simplified and displayed:
```lofy
1 + 2
// Shows 3 : Nat
3 * 2
// Shows 6 : Nat
```
Expressions can be complex and include function/lambda expression applications (beta reductions).
This means that comparing if they are the same is troublesome. To effectively compare them they need to be reduced to their *normal form*,
which is just the simplest way to write them.
In the [elaborator](self) expressions are implemented with the [CoreExpr](core_ast::CoreExpr).
Whenever we refer to an *expression*, we really mean this enum.

An expression can be evaluated, transforming it into a value. A value is a piece of data that exists in the interpreter and represents the result of a computation.
In lofy, the only values are applications of data and type constructors (such as ```Z```, ```Nat```, ```Type``` or a lambda expression ```|...| {  }```).
Values as implemented using the [Val](evaluation::value::Val) type.
Evaluation is the process of turning an expression into a value, simplifying it in the process.
More precisely, all beta reductions that make up the expression graph are eliminated.
It solves the issue of beta-equivalence, allowing us to compare expressions by first evaluating them.
The exception to this are all lambdas that are used as expressions and never actually applied to arguments, because
a [lambda value](evaluation::value::ValKind::Lambda) is lazy and stores a [CoreExpr](core_ast::CoreExpr) on the inside.
Comparing such values is covered further in [value module](evaluation::value).
Evaluation is done via a trait [Eval](evaluation::value::Eval) implemented by [Val](evaluation::value::Val).

### Neutral values
Some expressions cannot be fully evaluated, for example when a function definition introduces an argument and that argument is used somewhere in the body.
In such cases the value of such an argument is a *neutral value* that is a value that is *stuck* or currently impossible to calculate yet.
There are a few forms of neutral values, which will be covered later. They are implemented by the [Neut](evaluation::value::Neut) type.

### Types

Because Lofy is dependently typed, types function as any other value. (Remember that values are created by **data constructors** and **type constructors**).
This means that type checking is tightly coupled with evaluation, as types cannot be compared and verified if they're not evaluated first.
Lofy has a hierarchy of universes: `Type(i) : Type(i + 1)`. `Type` is shorthand for `Type(0)`.

### Data family universe inference

For each data family, the interpreter takes the maximum universe level of its constructor field types, starting at `Type(0)`. Parameters contribute only when used as field types; indices and constructor return types do not contribute. The family and its constructors are then rebuilt using the inferred level.

Direct recursive fields are accepted and do not raise the level:

```lofy
data Chain { end, link(rest: Chain) }
```

#### Unsupported recursive occurrences

After normalization, a field type may contain the family only as a direct family application, with arguments that do not themselves contain the family. Other recursive occurrences are rejected with `UnsupportedRecursiveOccurrence`. This is a limitation of universe inference, not a strict-positivity check.

For example, these shapes are unsupported:

```lofy
data Bad { bad(f: Fun(Bad, Nat)) }
data Tree { node(children: List(Tree)) }
```

The same restriction applies when the occurrence is inside a match or a function body. For example, `Select(D, b)` is rejected if a stuck match in `Select` has a branch containing `D`:

```lofy
data Bool { yes, no }
data Nat { Z, S(n: Nat) }
let Select = |A: Type, b: Bool| -> Type {
    match b { yes => A, no => Nat }
};
data D { leaf, node(b: Bool, value: Select(D, b)) }
```

A match or recursive function is not rejected just for appearing in a field type: it is accepted when the normalized expression contains no occurrence of the family. The check examines normalized expressions; an expression rejected earlier by parsing or type checking is not an inference failure.

### Reading back

Values are implementation details of the interpeter and do not directly reflect the language the user wrote the program in.
One could think of a value as a representative of a whole class of core expressions under beta equivalence.
We can turn a value into an expression in *normal form* with the [read_back](read_back::ReadBackVal) function.

## The elaborating type checker

As mentioned before, elaboration consists of type checking and simplifying a raw expression ([`parser::ast::Expr`]).
It is implemented using the following:
- [`checker::TypeChecker`] trait consisting of two methods that both operate on a raw expression:
    - [synth](checker::TypeChecker::synth) - produces an elaborated expression, while also *synthesizing* it's type from the syntax information
    - [check](checker::TypeChecker::check) - produces an elaborated expression, while also veryfying that it's type matches a given type
- [`read_back::ReadBackVal`] trait implemented for [Val](evaluation::value::Val):
    -  [read_back](read_back::ReadBackVal::read_back) - transforms a value back into a [CoreExpr](core_ast::CoreExpr) using the provided type as guidance.
- [`read_back::ReadBackNeut`] trait implemented for neutral values.
    - [read_back](read_back::ReadBackNeut::read_back) - transforms a neutral value back into a [CoreExpr](core_ast::CoreExpr). This is possible because neutral values store their type information.
- [Ctx](context::Ctx) a struct that represents a *typing context* usually denoted with the letter gamma.
  It implements a method:
    - [define](context::Ctx::define) that allows us to introduce terms into the typing context, for example when entering a function definiton that has an argument ```x: X```. See [Ctx](context::Ctx) for more details.

The standard pattern of elaborating an expression is as follows:
```
                                                                        Normalized   
                       Type checked            Evaluated                as a CoreExpr
                    ┌────────────────┐        ┌──────────┐             ┌────────────┐
┌─────────┐ synth() │ ElaboratedType │ eval() │ EvalType │ read_back() │ NormalType │
│ RawExpr ├────────►│       +        ├───────►│          ├────────────►│            │
└─────────┘         │ ElaboratedExpr │        │ EvalExpr │             │ NormalExpr │
                    └────────────────┘        └──────────┘             └────────────┘
```
Chaining these functions together we manage to simplify all core expressions into their normal forms. 
This constitutes all computatations done by a Lofy program.
It's important to note that to compare many expressions, such as types, we don't need to read them back. In most cases evaluation suffices.
Reading back is done to provide the user with an expression that resembles the initial language they wrote their program in.

### Notes on unbounded recursion in ```lofyrs```
These functions all call each other, which is currently handled with recursion. 
This could be a problem for big lofy programs that would end up filling the call stack.

## Further reading
Reading [the bidirectional type checker tutorial](https://davidchristiansen.dk/tutorials/nbe/#%28part._.Values_and_.Normalization%29) by David Thrane Christiansen is
highly encouraged as the Lofy type checker is inspired by it. 
