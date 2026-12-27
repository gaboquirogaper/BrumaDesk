use std::{env, fs, path::PathBuf};

fn main() {
    // El manifiesto por defecto declara Windows 10/11 y DPI por monitor.
    embed_manifest::embed_manifest(embed_manifest::new_manifest("Bruma.Escritorio")).unwrap();
    // El enlazador de MinGW clásico no lee archivos .res; ahí el programa queda sin icono propio.
    let var = |k: &str| env::var(k).unwrap_or_default();
    if var("CARGO_CFG_TARGET_ENV") == "msvc" || var("CARGO_CFG_TARGET_ABI") == "llvm" {
        let out = PathBuf::from(var("OUT_DIR")).join("icono.res");
        fs::write(&out, res(&fs::read("bruma.ico").unwrap())).unwrap();
        println!("cargo:rustc-link-arg-bins={}", out.display());
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=bruma.ico");
}

/// Convierte un .ico en un archivo de recursos: una entrada por tamaño y el grupo que las reúne.
fn res(ico: &[u8]) -> Vec<u8> {
    fn add(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(32u32.to_le_bytes());
        for v in [0xFFFF, kind, 0xFFFF, id, 0, 0, 0x1010, 0, 0, 0, 0, 0] { out.extend(u16::to_le_bytes(v)) }
        out.extend(data);
        while out.len() % 4 != 0 { out.push(0) }
    }
    let n = u16::from_le_bytes([ico[4], ico[5]]);
    let mut out = vec![];
    add(&mut out, 0, 0, &[]);
    out[20..24].fill(0);
    let mut group = ico[..6].to_vec();
    for i in 0..n {
        let e = &ico[6 + 16 * i as usize..][..16];
        let at = |k: usize| u32::from_le_bytes(e[k..k + 4].try_into().unwrap()) as usize;
        add(&mut out, 3, i + 1, &ico[at(12)..][..at(8)]);
        group.extend(&e[..12]);
        group.extend((i + 1).to_le_bytes());
    }
    add(&mut out, 14, 1, &group);
    out
}
