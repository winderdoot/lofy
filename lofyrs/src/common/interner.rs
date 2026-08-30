use std::{ffi::os_str::Display, num::NonZeroU32};
use lasso::{Rodeo, Key};

/// Type used to represent an integer id for symbols (strings) in the program
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Symbol(pub NonZeroU32);

unsafe impl Key for Symbol {
    fn into_usize(self) -> usize {
        (self.0.get() - 1) as usize
    }

    fn try_from_usize(int: usize) -> Option<Self> {
        u32::try_from(int)
            .ok()
            .and_then(|val| val.checked_add(1))
            .and_then(NonZeroU32::new)
            .map(Self)
    }
}

impl std::fmt::Display for Symbol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

pub struct Interner(Rodeo<Symbol>);

impl Default for Interner {
    fn default() -> Self {
        Self(Rodeo::<Symbol>::new())
    }
}

impl Interner {
    pub fn get_or_intern(&mut self, val: &str) -> Symbol {
        self.0.get_or_intern(val)
    }

    pub fn resolve<'a>(&'a mut self, key: &Symbol) -> &'a str {
        self.0.resolve(key)
    }
}

#[cfg(test)]
mod tests {
    use test_case::test_case;
    use super::*;

    #[test]
    fn test_key_symbol_into_usize() {
        let orig_int = 21;
        let symbol = Symbol(NonZeroU32::new(orig_int).unwrap());
        let int = symbol.into_usize();
        assert_eq!(int, 20);
    }

    #[test_case(0, Some(Symbol(NonZeroU32::new(1).unwrap())) ; "0_returns_some1")]
    #[test_case(12, Some(Symbol(NonZeroU32::new(13).unwrap())) ; "12_returns_some13")]
    fn test_key_symbol_try_from_usize(int: usize, expected: Option<Symbol>) {
        let res = <Symbol as Key>::try_from_usize(int);
        assert_eq!(res, expected);
    }
}