use thiserror::Error;

#[derive(Error, Debug, Clone)]
pub enum ModuleError {
    #[error("Cyclical module dependency found: {}", file_cycle.join(" -> "))]
    CyclicalDependency {
        file_cycle: Vec<String>,
    },
}
