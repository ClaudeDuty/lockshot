//! The Windows resources every Lockshot executable has (`lockshot.rc`): the icon, the manifest
//! and the details Windows shows in the file's properties. Included by each program's build.rs.

/// Embeds the resources, unless the build is for another system. `program` is the one that
/// `lockshot.rc` names the executable after: `CAPTURE`, `GALLERY` or `COMMAND_LINE`.
pub fn embed(program: &str) {
    println!("cargo:rerun-if-changed=../../assets");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut macros = vec![program.to_owned()];
    for part in ["MAJOR", "MINOR", "PATCH"] {
        let number = std::env::var(format!("CARGO_PKG_VERSION_{part}"))
            .expect("Cargo tells build scripts the version");
        macros.push(format!("VERSION_{part}={number}"));
    }
    if let Err(error) =
        embed_resource::compile("../../assets/lockshot.rc", macros).manifest_required()
    {
        panic!("the Windows resources do not compile: {error}");
    }
}
