//! Embeds the icon and the manifest (`assets/lockshot.rc`) into the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=../../assets");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if let Err(error) = embed_resource::compile("../../assets/lockshot.rc", embed_resource::NONE)
        .manifest_required()
    {
        panic!("the Windows resources do not compile: {error}");
    }
}
