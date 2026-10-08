# Lofy - making programming with dependent types Fun!

## What is Lofy
Lofy is a minimalistic, functional, dependently typed langauge.
It's designed to be simple and easy to learn for someone who doesn't know a lot about type theory.
The interpreter for Lofy is a Rust program called ```lofyrs```.
The ```lofyrs``` interpreter functions as both:
- A tool for loading, interpreting and executing lofy programs.
- An interactive command line environment where the user can use loaded definitons, write new ones and evaluate expressions,
inspecting their types and values.

## Top level architecture

At the top level ```lofyrs``` is structured as follows:

```
┌─────────────┐  parser  ┌────────┐ elaborator  ┌──────────┐
│ Lofy source ├─────────►│ RawAst ├────────────►│ CoreExpr │
└─────────────┘          └────────┘             └──────────┘
```

### **parser**:  
module responsible for implementing the Lofy language grammar. It's output is
the [`RawAst`] struct, that contains a list of all top level declarations and output expressions that
are to be evaluated. The parser is implemented using the [`chumsky`] crate.

### **elaborator**:  
the core module that combines evaluation and type checking. In a dependently typed language 
it is impossible to separate the runtime from type checking, as both *depend* on each other.  
The elaboration pipeline can be summarised as:
1. Symbol ordering - Lofy does not enforce definitions to appear before their usage.
    However a lofy program must still follow the shape of an acyclic directed graph.
    Mutually recursive definitons are currently not supported.
2. Type checking top level definitons - this ensures correctness of a program.
    See [`elaborator`] and [`elaborator::checker`] for details.
3. Evaluation - a Lofy program can contain many free floating expressions that are not bound to a name. They are type checked and evaluated in the order
    that they appear in the program. Then, for each expression it's computed value and type are displayed.


## Core concepts to read about

- [elaboration](elaborator)
- [type context](elaborator::context)
- [core ast](elaborator::core_ast)
- [globals](elaborator::globals)
- [values](elaborator::evaluation::value)