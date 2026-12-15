fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=build/windows.rc");
        println!("cargo:rerun-if-changed=build/windows.manifest");
        println!("cargo:rerun-if-changed=build/icon.ico");
        embed_resource::compile("build/windows.rc", embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }
}
