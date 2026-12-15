//! Compiles the gallery's `.slint` files into Rust. Only Windows targets have a gallery until
//! the X11 adapters arrive, so other targets skip it.

fn main() {
    println!("cargo:rerun-if-changed=ui");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let config = slint_build::CompilerConfiguration::new()
        .with_edition((1, 19))
        .with_style("fluent".into());
    if let Err(error) = slint_build::compile_with_config("ui/main.slint", config) {
        panic!("the gallery's .slint files do not compile: {error}");
    }
    // The icon and the manifest (`assets/lockshot.rc`), as in every Lockshot executable.
    println!("cargo:rerun-if-changed=../../assets");
    if let Err(error) = embed_resource::compile("../../assets/lockshot.rc", embed_resource::NONE)
        .manifest_required()
    {
        panic!("the Windows resources do not compile: {error}");
    }
}
