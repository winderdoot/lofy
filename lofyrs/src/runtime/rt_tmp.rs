use std::collections::HashMap;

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
    values: HashMap<String, Object>
}

impl Environment {
    fn new() -> Self {
        Environment { values: HashMap::new() }
    }
}

// #[derive(Clone, Debug)]
// pub struct FunctionDef {
//     name: String,
//     args: Vec<String>,
//     body: TmpAst
// }

// impl FunctionDef {
//     fn new(name: String, args: Vec<String>, body: TmpAst) -> Self {
//         FunctionDef { name, args, body }
//     }
// }

#[derive(Clone, Debug)]
pub struct Function {
    name: String,
    body: TmpAst,
    args: Vec<String>,
    closure: Environment,
}

impl Function {
    fn new(name: String, body: TmpAst, args: Vec<String>, closure: Environment) -> Self {
        Function { name, body, args, closure }
    }

    fn no_env(name: String, body: TmpAst, args: Vec<String>) -> Self {
        Function { name, body, args, closure: Environment::new() }
    }
}

#[derive(Clone, Debug)]
pub struct DataDecl {
    name: String,
    parameters: Vec<String>,
    indices_num: usize,
    constructors: HashMap<String, Function>
} 

impl DataDecl {
    fn new(
        name: String, 
        parameters: Vec<String>, 
        indices_num: usize, 
        constructors: HashMap<String, Function>
    ) -> Self {
        DataDecl { name, parameters, indices_num, constructors }
    }
}

#[derive(Clone, Debug)]
pub struct DataObj {
    decl: DataDecl,
    constructor: String,
    values: HashMap<String, Object>,
    parameters: HashMap<String, Object>,
    indices: HashMap<String, Object>
}

impl DataObj {
    fn new(
        decl: DataDecl, 
        constructor: String, 
        values: HashMap<String, Object>,
        parameters: HashMap<String, Object>,
        indices: HashMap<String, Object>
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