//! Índice de nombres en disco y búsqueda. El índice lo crea un proceso aparte (--indexar) y se consulta
//! con memoria mapeada, así que no ocupa RAM propia de Bruma. Solo guarda nombres, rutas y fechas; nunca contenido.
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sort { App, Folder, File }
#[derive(Clone, Debug)]
pub struct Hit { pub sort: Sort, pub name: String, pub path: String, pub score: i32 }
/// Última consulta pedida: las anteriores se abandonan.
pub static GEN: AtomicU32 = AtomicU32::new(0);
pub const MAX_APPS: usize = 4;
pub const MAX_FILES: usize = 7;

pub fn index_file() -> PathBuf { crate::config::file().with_file_name("bruma-indice.txt") }

/// Minúsculas y sin acentos, para que "diseno" encuentre "Diseño".
pub fn fold(s: &str, out: &mut String) {
    out.clear();
    for c in s.chars() {
        if c.is_ascii() { out.push(c.to_ascii_lowercase()); continue }
        for l in c.to_lowercase() {
            out.push(match l { 'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a', 'é' | 'è' | 'ë' | 'ê' => 'e', 'í' | 'ì' | 'ï' | 'î' => 'i', 'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o', 'ú' | 'ù' | 'ü' | 'û' => 'u', 'ñ' => 'n', 'ç' => 'c',
                '\u{300}'..='\u{36f}' => continue, o => o });
        }
    }
}
/// Qué tan bien encaja una palabra en un nombre ya normalizado.
fn fit(name: &str, tok: &str) -> Option<i32> {
    let mut best = None;
    for (i, _) in name.match_indices(tok) {
        let edge = name[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let s = if i == 0 { 100 } else if edge { 70 } else { 30 };
        best = best.max(Some(s));
        if s >= 70 { break }
    }
    best
}
fn initials(name: &str) -> String { name.split(|c: char| !c.is_alphanumeric()).filter_map(|w| w.chars().next()).collect() }

pub fn score_app(name: &str, toks: &[String]) -> Option<i32> {
    let mut t = 0;
    for k in toks {
        t += match fit(name, k) { Some(s) => s, None if toks.len() == 1 && k.len() > 1 && initials(name).starts_with(k.as_str()) => 60, None => return None };
    }
    let low = ["uninstall", "desinstalar", "readme", "help"].iter().any(|w| name.contains(w));
    Some(t / toks.len() as i32 - (name.len() as i32 / 4).min(20) - if low { 50 } else { 0 })
}
pub fn score_file(name: &str, in_path: &[bool], toks: &[String], age_h: i64) -> Option<i32> {
    let (mut t, mut any) = (0, false);
    for (k, p) in toks.iter().zip(in_path) {
        match fit(name, k) { Some(s) => { t += s; any = true } None if *p => t += 25, None => return None }
    }
    if !any { return None }
    let fresh = match age_h { i64::MIN..=48 => 25, 49..=336 => 18, 337..=1440 => 10, 1441..=8760 => 4, _ => 0 };
    let exact = toks.len() == 1 && (name == toks[0] || name.rsplit_once('.').is_some_and(|x| x.0 == toks[0]));
    Some(t / toks.len() as i32 + fresh + if exact { 25 } else { 0 } - (name.len() as i32 / 6).min(15))
}
fn hours() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 3600) }

/// Recorre el texto del índice. Devuelve None si llegó otra consulta mientras tanto.
pub fn scan(text: &str, query: &str, gen: u32, now: i64) -> Option<Vec<Hit>> {
    let mut b = String::new();
    fold(query, &mut b);
    let toks: Vec<String> = b.split_whitespace().map(String::from).collect();
    if toks.is_empty() { return Some(vec![]) }
    let (mut apps, mut files): (Vec<Hit>, Vec<Hit>) = (vec![], vec![]);
    let (mut dir, mut in_path) = ("", vec![false; toks.len()]);
    let cut = |v: &mut Vec<Hit>, n: usize| { v.sort_by(|a, b| b.score.cmp(&a.score).then(a.name.len().cmp(&b.name.len()))); v.truncate(n) };
    for (n, line) in text.lines().enumerate() {
        if n & 4095 == 0 && GEN.load(Ordering::Relaxed) != gen { return None }
        let mut f = line.splitn(3, '\t');
        match (f.next(), f.next(), f.next()) {
            (Some("P"), Some(p), _) => { dir = p; fold(p, &mut b); for (o, t) in in_path.iter_mut().zip(&toks) { *o = b.contains(t.as_str()) } }
            (Some("A"), Some(name), Some(id)) => {
                fold(name, &mut b);
                if let Some(score) = score_app(&b, &toks) { apps.push(Hit { sort: Sort::App, name: name.into(), path: id.into(), score }) }
            }
            (Some(k), Some(h), Some(name)) => {
                fold(name, &mut b);
                if let Some(s) = score_file(&b, &in_path, &toks, now - h.parse::<i64>().unwrap_or(0)) {
                    let folder = k == "D";
                    files.push(Hit { sort: if folder { Sort::Folder } else { Sort::File }, name: name.into(), path: format!("{}\\{name}", dir.trim_end_matches('\\')), score: s + if folder { 6 } else { 0 } });
                    if files.len() > 400 { cut(&mut files, MAX_FILES) }
                }
            }
            _ => {}
        }
    }
    cut(&mut apps, MAX_APPS);
    cut(&mut files, MAX_FILES);
    apps.extend(files);
    Some(apps)
}

/// Consulta el índice sin cargarlo en memoria propia.
pub fn query(q: &str, gen: u32) -> Option<Vec<Hit>> { unsafe {
    let f = std::fs::File::open(index_file()).ok()?;
    let len = f.metadata().ok()?.len() as usize;
    if len == 0 { return Some(vec![]) }
    use std::os::windows::io::AsRawHandle;
    let m = CreateFileMappingW(HANDLE(f.as_raw_handle()), None, PAGE_READONLY, 0, 0, None).ok()?;
    let v = MapViewOfFile(m, FILE_MAP_READ, 0, 0, len);
    let r = if v.Value.is_null() { None } else {
        let bytes = std::slice::from_raw_parts(v.Value as *const u8, len);
        let r = std::str::from_utf8(bytes).ok().and_then(|t| scan(t, q, gen, hours()));
        let _ = UnmapViewOfFile(v);
        r
    };
    let _ = CloseHandle(m);
    r
} }

fn skip(n: &str) -> bool {
    n.starts_with(['.', '$']) || ["appdata", "node_modules", "__pycache__", "venv", "site-packages", "system volume information", "windows", "program files", "program files (x86)", "programdata", "windowsapps", "steamapps", "appcache", "vendor", "gpucache", "dawncache"].iter().any(|x| n.eq_ignore_ascii_case(x))
}
fn apps(w: &mut impl Write) -> Result<()> { unsafe {
    let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
    let e: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
    let mut one = [None];
    while e.Next(&mut one, None).is_ok() {
        let Some(i) = one[0].take() else { break };
        let get = |k| i.GetDisplayName(k).map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s });
        if let (Ok(n), Ok(id)) = (get(SIGDN_NORMALDISPLAY), get(SIGDN_PARENTRELATIVEPARSING)) {
            if !n.contains(['\t', '\n']) && !id.starts_with("http") { let _ = writeln!(w, "A\t{n}\tshell:AppsFolder\\{id}"); }
        }
    }
    Ok(())
} }
/// Carpeta personal y demás discos internos, sin carpetas de sistema ni enlaces.
pub fn build() -> std::io::Result<()> {
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    let tmp = index_file().with_extension(format!("{}.tmp", std::process::id()));
    let mut w = std::io::BufWriter::with_capacity(256 * 1024, std::fs::File::create(&tmp)?);
    let _ = apps(&mut w);
    let mut stack: Vec<PathBuf> = vec![];
    let sys = std::env::var("SystemDrive").unwrap_or("C:".into()).to_uppercase();
    for l in b'A'..=b'Z' {
        let r = format!("{}:\\", l as char);
        if unsafe { GetDriveTypeW(&HSTRING::from(&r)) } == 3 && !r.starts_with(&sys) { stack.push(r.into()) }
    }
    if let Ok(p) = std::env::var("USERPROFILE") { stack.push(p.into()) }
    let (mut n, home) = (0, stack.len() - 1);
    let mut early = index_file().exists();
    while let Some(d) = stack.pop() {
        // Al terminar la carpeta personal (va primero) se publica lo que hay, para poder buscar cuanto antes.
        if !early && stack.len() < home { early = true; w.flush()?; let _ = std::fs::copy(&tmp, index_file()); }
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let rd: Vec<_> = rd.flatten().collect();
        // Carpeta de un programa instalado: sus apps ya salen del menú Inicio y el resto es ruido.
        if rd.iter().filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("dll"))).take(2).count() == 2 { continue }
        writeln!(w, "P\t{}", d.display())?;
        for e in rd {
            use std::os::windows::fs::MetadataExt;
            let (Ok(t), Ok(m)) = (e.file_type(), e.metadata()) else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            if t.is_symlink() || m.file_attributes() & 6 != 0 || skip(&name) { continue }
            writeln!(w, "{}\t{}\t{name}", if t.is_dir() { "D" } else { "F" }, m.last_write_time() as i64 / 36_000_000_000 - 3_234_576)?;
            if t.is_dir() { stack.push(e.path()) }
            n += 1;
        }
        if n > 3_000_000 { break }
    }
    w.flush()?;
    drop(w);
    // Si justo hay una búsqueda leyendo el índice, se reintenta.
    for _ in 0..50 {
        if std::fs::rename(&tmp, index_file()).is_ok() { return Ok(()) }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    std::fs::remove_file(&tmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: &str = "A\tAdobe Photoshop 2026\tshell:x\nA\tVisual Studio Code\tshell:v\nP\tD:\\Clientes\\Sanilac\nF\t100\tDiseño final.psd\nF\t90000\tdiseno viejo.psd\nD\t5\tMañana\nP\tD:\\Otros\nF\t100\trediseño.txt\n";
    fn q(s: &str) -> Vec<String> { scan(T, s, GEN.load(Ordering::Relaxed), 90001).unwrap().into_iter().map(|h| h.name).collect() }
    #[test]
    fn acentos_y_orden() { assert_eq!(q("diseno"), ["diseno viejo.psd", "Diseño final.psd", "rediseño.txt"]); assert_eq!(q("MAÑANA"), ["Mañana"]); }
    #[test]
    fn apps_e_iniciales() { assert_eq!(q("photo"), ["Adobe Photoshop 2026"]); assert_eq!(q("vsc"), ["Visual Studio Code"]); }
    #[test]
    fn palabra_en_la_ruta() { assert_eq!(q("sanilac final"), ["Diseño final.psd"]); assert!(q("sanilac").is_empty()); assert!(q("  ").is_empty()); }
    #[test]
    fn ruta_completa() {
        let h = scan("P\tD:\\\nF\t1\ta.txt\n", "a", GEN.load(Ordering::Relaxed), 2).unwrap();
        assert_eq!(h[0].path, "D:\\a.txt");
    }
    #[test]
    fn epoca() { assert_eq!(116444736000000000i64 / 36_000_000_000, 3_234_576); }
}
