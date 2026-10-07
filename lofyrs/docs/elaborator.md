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
This solves the issue of beta-equivalence, meaning that in order to compare two expressions we just need to evaluate them first.
Evaluation is done via a trait [Eval](evaluation::value::Eval) implemented by [Val](evaluation::value::Val).

## Neutral values
Some expressions cannot be fully evaluated, for example when a function definition introduces an argument and that argument is used somewhere in the body.
In such cases the value of such an argument is a *neutral value* that is a value that is *stuck* or currently impossible to calculate yet.
There are a few forms of neutral values, which will be covered later. They are implemented by the [Neut](evaluation::value::Neut) type.

## Types

Because Lofy is dependently typed, types function as any other value. (Remember that values are created by **data constructors** and **type constructors**).
This means that type checking is tightly coupled with evaluation, as types cannot be compared and verified if they're not evaluated first.
In Lofy, all regular types are described by the type '```Type```' - the universe. The issue of describing the type of '```Type```' is not solved yet.

## The elaborating type checker

As mentioned before, elaboration consists of type checking and simplifying a raw expression ([`parser::ast::Expr`]).
It is implemented using the following traits and methods:
- [`checker::TypeChecker`] trait consisting of two methods that both operate on a raw expression:
    - [synth](checker::TypeChecker::synth) - produces an elaborated expression, while also *synthesizing* it's type from the syntax information
    - [check](checker::TypeChecker::check) - produces an elaborated expression, while also veryfying that it's type matches a given type
- [`read_back::ReadBackVal`] trait implemented for [Val](evaluation::value::Val):
    -  [read_back](read_back::ReadBackVal::read_back) - transforms a value back into a [CoreExpr](core_ast::CoreExpr) using the provided type as guidance.
- [`read_back::ReadBackNeut`] trait implemented for neutral values.
    - [read_back](read_back::ReadBackNeut::read_back) - transforms a neutral value back into a [CoreExpr](core_ast::CoreExpr).
    This is possible because neutral values store their type information.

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

These functions all call each other, which is currently handled with recursion. (Which could be a problem for big lofy programs).



