use std::fs;
use std::path::PathBuf;

use lofyrs::{
    elaborator::context::Ctx,
    errors::{lofy::LofyError, module::ModuleError},
};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "lofyrs_test_{}_{}_{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let full = self.path.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&full, content).unwrap();
        full
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn load_lofy_lib_modules_with_imports() {
    for path in [
        "lofy_lib/bool.lofy",
        "lofy_lib/pair.lofy",
        "lofy_lib/peano.lofy",
        "lofy_lib/vec.lofy",
        "lofy_lib/nat_proofs.lofy",
    ] {
        let mut ctx = Ctx::default();
        ctx.load_file(path)
            .unwrap_or_else(|e| panic!("Failed to load {path}: {e}"));
    }
}

#[test]
fn diamond_dependency_loads_shared_module_once() {
    let dir = TempDir::new("diamond");
    dir.write("base.lofy", "data Nat { Z, S(n: Nat) }\n");
    dir.write(
        "left.lofy",
        "import \"base.lofy\";\nlet one = S(Z);\n",
    );
    dir.write(
        "right.lofy",
        "import \"base.lofy\";\nlet two = S(S(Z));\n",
    );
    let top = dir.write(
        "top.lofy",
        "import \"left.lofy\";\nimport \"right.lofy\";\nlet three = S(two);\nthree\n",
    );

    let mut ctx = Ctx::default();
    let out = ctx.eval_file(top.to_str().unwrap()).unwrap();
    assert_eq!(out, vec!["3: Nat"]);
}

#[test]
fn relative_paths_across_subdirectories() {
    let dir = TempDir::new("subdirs");
    dir.write("shared/nat.lofy", "data Nat { Z, S(n: Nat) }\n");
    dir.write(
        "nested/inc.lofy",
        "import \"../shared/nat.lofy\";\nfun inc(n: Nat) -> Nat { S(n) }\n",
    );
    let main = dir.write(
        "main.lofy",
        "import \"nested/inc.lofy\";\ninc(1)\n",
    );

    let mut ctx = Ctx::default();
    let out = ctx.eval_file(main.to_str().unwrap()).unwrap();
    assert_eq!(out, vec!["2: Nat"]);
}

#[test]
fn self_import_cycle_detected() {
    let dir = TempDir::new("self_cycle");
    let a = dir.write("a.lofy", "import \"a.lofy\";\n");

    let mut ctx = Ctx::default();
    let err = ctx.load_file(a.to_str().unwrap()).unwrap_err();
    match err {
        LofyError::Module(ModuleError::CyclicalDependency { file_cycle }) => {
            assert_eq!(file_cycle.len(), 1);
        }
        other => panic!("Expected CyclicalDependency, got: {other:?}"),
    }
}

#[test]
fn multi_file_cycle_detected() {
    let dir = TempDir::new("multi_cycle");
    let a = dir.write("a.lofy", "import \"b.lofy\";\n");
    dir.write("b.lofy", "import \"c.lofy\";\n");
    dir.write("c.lofy", "import \"a.lofy\";\n");

    let mut ctx = Ctx::default();
    let err = ctx.load_file(a.to_str().unwrap()).unwrap_err();
    match err {
        LofyError::Module(ModuleError::CyclicalDependency { file_cycle }) => {
            assert_eq!(file_cycle.len(), 3);
        }
        other => panic!("Expected CyclicalDependency, got: {other:?}"),
    }
}
