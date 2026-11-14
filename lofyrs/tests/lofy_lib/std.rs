use lofyrs::elaborator::context::Ctx;

#[test]
fn load_std_lofy_succeeds() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/std.lofy").unwrap();
}
