use std::collections::HashMap;

use crate::commons::symbol::Symbol;

pub trait Interpreter {
    fn interpret(prog: TmpAst) /* -> some_type_? */;
}

pub struct TreeWalkingInterpreter {}

impl Interpreter for TreeWalkingInterpreter {
    fn interpret(prog: TmpAst)  {
        todo!("This will do something one day")
    }
}

// this will be replaced during integration with other parts of the project
#[derive(Clone, Debug)]
pub struct TmpAst;

// type to place while im still figuring things out
#[derive(Clone, Debug)]
pub struct Sth;

#[derive(Clone, Debug)]
pub enum Object {
    Callable(Function),
    Class(DataObj),
    Type(Type)
}

impl Object {
    fn callable(fun: Function) -> Self {
        Object::Callable(fun)
    }

    fn class(klass: DataObj) -> Self {
        Object::Class(klass)
    }

    fn typ(typ: Type) -> Self {
        Object::Type(typ)
    }
}

#[derive(Clone, Debug)]
pub struct Environment {
    values: HashMap<Symbol, Object>
}

impl Environment {
    fn new() -> Self {
        Environment { values: HashMap::new() }
    }
}

// #[derive(Clone, Debug)]
// pub struct FunctionDef {
//     name: Symbol,
//     args: Vec<Symbol>,
//     body: TmpAst
// }

// impl FunctionDef {
//     fn new(name: Symbol, args: Vec<Symbol>, body: TmpAst) -> Self {
//         FunctionDef { name, args, body }
//     }
// }

#[derive(Clone, Debug)]
pub struct Function {
    name: Symbol,
    body: TmpAst,
    args: Vec<Symbol>,
    closure: Environment,
}

impl Function {
    fn new(name: Symbol, body: TmpAst, args: Vec<Symbol>, closure: Environment) -> Self {
        Function { name, body, args, closure }
    }

    fn no_env(name: Symbol, body: TmpAst, args: Vec<Symbol>) -> Self {
        Function { name, body, args, closure: Environment::new() }
    }
}

#[derive(Clone, Debug)]
pub struct DataDecl {
    name: Symbol,
    parameters: Vec<Symbol>,
    indices_num: usize,
    constructors: HashMap<Symbol, Function>
} 

impl DataDecl {
    fn new(
        name: Symbol, 
        parameters: Vec<Symbol>, 
        indices_num: usize, 
        constructors: HashMap<Symbol, Function>
    ) -> Self {
        DataDecl { name, parameters, indices_num, constructors }
    }
}

#[derive(Clone, Debug)]
pub struct DataObj {
    decl: DataDecl,
    constructor: Symbol,
    values: HashMap<Symbol, Object>,
    parameters: HashMap<Symbol, Object>,
    indices: HashMap<Symbol, Object>
}

impl DataObj {
    fn new(
        decl: DataDecl, 
        constructor: Symbol, 
        values: HashMap<Symbol, Object>,
        parameters: HashMap<Symbol, Object>,
        indices: HashMap<Symbol, Object>
    ) -> Self {
        DataObj { decl, constructor, values, parameters, indices }
    }
}

#[derive(Clone, Debug)]
pub struct Type {
    decl: DataDecl,
    parameters: Vec<Object>,
    indices: Vec<Object>
}

impl Type {
    fn new(decl: DataDecl, parameters: Vec<Object>, indices: Vec<Object>) -> Self {
        Type { decl, parameters, indices }
    }
}