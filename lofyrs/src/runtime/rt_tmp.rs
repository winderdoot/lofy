use std::collections::HashMap;

pub trait Interpreter {
    fn interpret(prog: TmpAst) /* -> some_type_? */;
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
    Struct(DataObj),
    Type
}

#[derive(Clone, Debug)]
pub struct Environment {
    values: HashMap<String, Object>
}

#[derive(Clone, Debug)]
pub struct FunctionDef {
    name: String,
    args: Vec<String>,
    body: TmpAst
}

#[derive(Clone, Debug)]
pub struct Function {
    body: TmpAst,
    args: Vec<String>,
    closure: Environment,
}

#[derive(Clone, Debug)]
pub struct DataDecl {
    name: String,
    parameters: Vec<String>,
    indices: Vec<String>,
    constructors: HashMap<String, FunctionDef>
} 

#[derive(Clone, Debug)]
pub struct DataObj {
    decl: DataDecl,
    constructor: String,
    values: HashMap<String, Object>,
    parameters: HashMap<String, Object>,
    indices: HashMap<String, Object>
}

#[derive(Clone, Debug)]
pub struct Type {
    decl: DataDecl,
    parameters: HashMap<String, Object>,
    indices: HashMap<String, Object>
}