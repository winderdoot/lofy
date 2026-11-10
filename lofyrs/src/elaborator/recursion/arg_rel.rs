#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArgRel {
    Le,
    Lt,
    None
}

impl ArgRel {
    pub fn compose(x: &Self, y: &Self) -> ArgRel {
        match (x, y) {
            (ArgRel::Le, ArgRel::Le) => ArgRel::Le,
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
            (ArgRel::Le, ArgRel::Le) => ArgRel::Le,
        }
    }
}