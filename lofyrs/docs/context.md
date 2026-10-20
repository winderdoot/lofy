# Language execution context

This module implements the [`Ctx`] struct, which serves as both:
- The typing context of a program (stores the type of each symbol)
- The runtime environment of a program (stores the definition of each symbol)

Both of those concepts function on a scoped basis - for example
when we parse a function definitions:
```
fun f(X: Type, x: X) -> X {
    ...
}
```
Before analysing the body of the function we need to enter the *function's scope*.
This is done with the [enter_scope](Ctx::enter_scope) function.
In this scope the symbols ```X``` and ```x``` are available, meaning that we store
their definition (in this case they are bound variables meaning that the definition is just a neutral value)
and thier type. The symbols are introduced from left to right. As we can see - x's definitions depends on the definition of X.
This scope lasts until the end of the function.
After calculating the type and value of the lambda expression that represents the function, the scope is exited
and then the name of the function is introduced into the global scope. Exiting a scope is done with the [exit_scope](Ctx::exit_scope) function

## Implementation

The [`Ctx`] struct implementation allows for nesting scopes, which is reflected in the Lofy grammar.
This is implemented with two vectors: [`Ctx::defs`] and [`Ctx::types`] that serve as a stack of definitions and types.
To decouple the core expressions of the language from symbols names that exist in the parser, we use a method called [De Brujin indices](https://en.wikipedia.org/wiki/De_Bruijn_index). This allows the stack to be a simple vector whose elements are accesed using those indices.

### De Brujin Indices

It's a technique that translates all symbols in a lambda calculus expression from string names to unsigned integers.
Whenever a new binder (lambda argument) is introduced, it's name is pushed onto the stack. Whenever this symbol is encountered in the body of the lambda,
it is replaced by the depth at which it is currently in the stack - that is 0 if it's the most recent variable, 1 if it's second and so forth:

```
λx.x        ---> λ0 
λx.λy.y+x   ---> λλ0+1
λx.x+λy.y+x ---> λ0+λ0+1
```

Notice that in the last example the symbol ```x``` is first represented by a 0 and then a 1, once a newer symbol is introduced.
Encountering a symbol in the body causes a lookup in the current stack, returning it's current index.
This method solves the issue of alpha-equivalence (comparing the value of two lambda expressions with differently named arguments)
and greatly simplifies the runtime.

### How are De Brujin Indices used in practice

Here are a few common patterns that occur in the codebase:
- To elaborate a lambda expression:
    1. Enter a new scope
    2. Introduce a binder
    3. Elaborate the body -> references to the argument symbol will be turned to De Brujin index 0
    4. Exit the scope -> now we can create a lambda expression with a fresh environment.
       All expression nodes that point to index 0 will be bound to the first argument when the lambda is applied.
- The value of a local binder in a function declaration is a [neutral](crate::elaborator::evaluation::value::ValKind::Neut).

There are a few types of neutrals as listed in [NeutKind](crate::elaborator::evaluation::value::NeutKind). Binders are implemented as [a level index](crate::elaborator::evaluation::value::NeutKind::Level). This means that they store the size of the context stack at the moment of their introduction. This allows us to translate such neutrals into De Brujin indices later.
