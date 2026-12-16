fn main() {
    println!("cargo:rerun-if-changed=assets/paste2term.rc");
    println!("cargo:rerun-if-changed=assets/paste2term.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for_everything("assets/paste2term.rc", embed_resource::NONE)
            .manifest_required()
            .expect("Could not embed the Windows application icon");
    }
}
