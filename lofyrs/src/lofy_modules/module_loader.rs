use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use crate::{
    common::graph::Graph,
    errors::{lofy::LofyError, module::ModuleError},
};

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ModuleLoader {
    loaded: HashSet<String>,
    deps: Graph<String>,
    sources: HashMap<String, String>,
}

impl ModuleLoader {
    /// Resolve relative paths using `base_file`'s parent directory if provided.
    pub fn resolve_path(base_file: Option<&Path>, raw_path: &str) -> Result<String, LofyError> {
        let path: PathBuf = match base_file.and_then(|p| p.parent()) {
            Some(dir) if Path::new(raw_path).is_relative() => dir.join(raw_path),
            _ => PathBuf::from(raw_path),
        };
        let canonical = std::fs::canonicalize(&path)?;
        Ok(canonical.to_string_lossy().into_owned())
    }

    pub fn is_loaded(&self, canonical_path: &str) -> bool {
        self.loaded.contains(canonical_path)
    }

    pub fn add_vertex(&mut self, canonical_path: String) {
        self.deps.add_vertex(canonical_path);
    }

    pub fn mark_loaded(&mut self, canonical_path: String) {
        self.deps.add_vertex(canonical_path.clone());
        self.loaded.insert(canonical_path);
    }

    pub fn add_source(&mut self, path: String, source: String) {
        self.sources.insert(path, source);
    }

    pub fn sources(&self) -> &HashMap<String, String> {
        &self.sources
    }

    /// Adds a dependency: "`from` imports `to`" and checks for cycles.
    pub fn add_dependency(&mut self, from: String, to: String) -> Result<(), LofyError> {
        self.deps.add_edge(from, to);
        if let Some(file_cycle) = self.deps.find_cycle() {
            return Err(ModuleError::CyclicalDependency { file_cycle }.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_loader_dag_and_loaded_tracking() {
        let mut loader = ModuleLoader::default();
        assert!(!loader.is_loaded("a.lofy"));
        loader.add_dependency("top.lofy".into(), "left.lofy".into()).unwrap();
        loader.add_dependency("top.lofy".into(), "right.lofy".into()).unwrap();
        loader.add_dependency("left.lofy".into(), "base.lofy".into()).unwrap();
        loader.add_dependency("right.lofy".into(), "base.lofy".into()).unwrap();

        loader.mark_loaded("base.lofy".into());
        assert!(loader.is_loaded("base.lofy"));
        assert!(!loader.is_loaded("top.lofy"));

        loader.add_source("base.lofy".into(), "data Nat { Z, S(n: Nat) }".into());
        assert_eq!(loader.sources().get("base.lofy").map(String::as_str), Some("data Nat { Z, S(n: Nat) }"));
    }

    #[test]
    fn module_loader_detects_self_and_multi_node_cycles() {
        let mut self_loader = ModuleLoader::default();
        let err = self_loader
            .add_dependency("a.lofy".into(), "a.lofy".into())
            .unwrap_err();
        assert!(matches!(
            err,
            LofyError::Module(ModuleError::CyclicalDependency { file_cycle }) if file_cycle.len() == 1
        ));

        let mut multi_loader = ModuleLoader::default();
        multi_loader.add_dependency("a.lofy".into(), "b.lofy".into()).unwrap();
        multi_loader.add_dependency("b.lofy".into(), "c.lofy".into()).unwrap();
        let err = multi_loader
            .add_dependency("c.lofy".into(), "a.lofy".into())
            .unwrap_err();
        assert!(matches!(
            err,
            LofyError::Module(ModuleError::CyclicalDependency { file_cycle }) if file_cycle.len() == 3
        ));
    }

    #[test]
    fn resolve_path_returns_io_error_for_nonexistent_file() {
        let err = ModuleLoader::resolve_path(None, "/definitely/nonexistent/lofy_file_12345.lofy")
            .unwrap_err();
        assert!(matches!(err, LofyError::IO(_)));
    }
}