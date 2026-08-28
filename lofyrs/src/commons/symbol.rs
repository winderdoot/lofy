use std::num::NonZeroU32;

/// Type used to represent an integer id for symbols (strings) in the program
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Symbol(pub NonZeroU32);