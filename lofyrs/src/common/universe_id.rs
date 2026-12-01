use std::{fmt, ops::{Add, AddAssign}};

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
/// Type describing a Universe index. The smallest universe is 'Type(0)'.
pub struct UniId(usize);

impl UniId {
    pub const ZERO: Self = Self(0);
    pub const ONE: Self = Self(1);

    #[inline]
    pub const fn new(val: usize) -> Self {
        Self(val)
    }

    #[inline]
    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }

    #[inline]
    pub const fn max(self, other: Self) -> Self {
        if self.0 >= other.0 {
            self
        } else {
            other
        }
    }
}

impl Add<usize> for UniId {
    type Output = Self;

    #[inline]
    fn add(self, rhs: usize) -> Self::Output {
        Self(self.0 + rhs)
    }
}

impl AddAssign<usize> for UniId {
    #[inline]
    fn add_assign(&mut self, rhs: usize) {
        self.0 += rhs;
    }
}

impl fmt::Display for UniId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uni_id_arithmetic_ordering() {
        assert_eq!(UniId::ZERO.next(), UniId::ONE);
        assert_eq!(UniId::ZERO + 3, UniId::new(3));
        assert_eq!(UniId::max(UniId::ONE, UniId::new(4)), UniId::new(4));
        assert_eq!(UniId::max(UniId::new(4), UniId::ONE), UniId::new(4));
        assert!(UniId::ZERO < UniId::ONE);

        let mut u = UniId::ONE;
        u += 2;
        assert_eq!(u, UniId::new(3));
    }
}