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