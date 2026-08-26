use std::collections::HashMap;

#[derive(Clone, Debug)]
pub enum Object {
    Callable,
    Struct
}

#[derive(Clone)]
pub struct Environment {
    values: HashMap<String, Object>
}

pub trait Interpreter {
    fn interpret(/* some kind of AST here */) /* -> some_type_? */;
}

pub struct Function {

}

pub struct Constructor {
    
}

pub struct DataDecl {

} 