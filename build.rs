fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=assets/sm809.ico");
    println!("cargo:rerun-if-changed=THIRD-PARTY-NOTICES.txt");
    embed_resource::compile_for(
        "assets/app.rc",
        ["sm809-auto-profile"],
        embed_resource::NONE,
    )
    .manifest_required()
    .expect("could not embed Windows resources");
}
