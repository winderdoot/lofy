#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArgRel {
    Eq,
    Lt,
    None
}

impl ArgRel {
    pub fn compose(x: &Self, y: &Self) -> ArgRel {
        match (x, y) {
            (ArgRel::Eq, ArgRel::Eq) => ArgRel::Eq,
            (_, ArgRel::None) => ArgRel::None,
            (ArgRel::None, _) => ArgRel::None,
            _ => ArgRel::Lt
        }
    }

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