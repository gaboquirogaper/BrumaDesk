fn main() {
    // El manifiesto por defecto declara Windows 10/11 y DPI por monitor.
    embed_manifest::embed_manifest(embed_manifest::new_manifest("Bruma.Escritorio")).unwrap();
    println!("cargo:rerun-if-changed=build.rs");
}
