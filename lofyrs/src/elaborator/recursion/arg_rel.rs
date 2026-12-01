/// Struct representing relations between arguments in matrices used for checking
/// recursive functions termination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArgRel {
    Eq,
    Lt,
    None
}

impl ArgRel {
    /// Composition of two relations
    pub fn compose(x: &Self, y: &Self) -> ArgRel {
        match (x, y) {
            (ArgRel::Eq, ArgRel::Eq) => ArgRel::Eq,
            (_, ArgRel::None) => ArgRel::None,
            (ArgRel::None, _) => ArgRel::None,
            _ => ArgRel::Lt
        }
    }

    /// From two relations choose stronger 
    /// Order from strongest to weakest: Lt, Eq, None
    pub fn stronger(x: &Self, y: &Self) -> ArgRel {
        match (x, y) {
            (ArgRel::None, _) => *y,
            (_, ArgRel::None) => *x,
            (ArgRel::Lt, _) => ArgRel::Lt,
            (_, ArgRel::Lt) => ArgRel::Lt,
            (ArgRel::Eq, ArgRel::Eq) => ArgRel::Eq,
        }
    }
}

#[cfg(test)]
pub mod test {
    use crate::elaborator::recursion::arg_rel::ArgRel::{self, Eq, Lt};
    use ArgRel::None as rNone;

    #[test]
    pub fn arg_rel_compose_works() {
        assert_eq!(ArgRel::compose(&Lt, &Lt), Lt);
        assert_eq!(ArgRel::compose(&Lt, &Eq), Lt);
        assert_eq!(ArgRel::compose(&Lt, &rNone), rNone);
        assert_eq!(ArgRel::compose(&rNone, &Lt), rNone);
        assert_eq!(ArgRel::compose(&rNone, &Eq), rNone);
        assert_eq!(ArgRel::compose(&rNone, &rNone), rNone);
        assert_eq!(ArgRel::compose(&Eq, &Lt), Lt);
        assert_eq!(ArgRel::compose(&Eq, &Eq), Eq);
        assert_eq!(ArgRel::compose(&Eq, &rNone), rNone);
    }

    #[test]
    pub fn arg_rel_stronger_works() {
        assert_eq!(ArgRel::stronger(&Lt, &Lt), Lt);
        assert_eq!(ArgRel::stronger(&Lt, &Eq), Lt);
        assert_eq!(ArgRel::stronger(&Lt, &rNone), Lt);
        assert_eq!(ArgRel::stronger(&rNone, &Lt), Lt);
        assert_eq!(ArgRel::stronger(&rNone, &Eq), Eq);
        assert_eq!(ArgRel::stronger(&rNone, &rNone), rNone);
        assert_eq!(ArgRel::stronger(&Eq, &Lt), Lt);
        assert_eq!(ArgRel::stronger(&Eq, &Eq), Eq);
        assert_eq!(ArgRel::stronger(&Eq, &rNone), Eq);
    }
}