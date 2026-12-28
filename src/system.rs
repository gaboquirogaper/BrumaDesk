//! Menú de sistema (lo que ofrecía el clic derecho en Inicio) y cierre de aplicaciones.
use super::*;
use windows::Win32::Security::*;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;

pub const FIRST: usize = 200;
/// Texto y destino; vacío = acción especial; "-" = separador.
const LIST: [(&str, &str); 17] = [
    ("Administrador de tareas", "taskmgr.exe"), ("Configuración", "ms-settings:"), ("Explorador de archivos", r"C:\Windows\explorer.exe"), ("Ejecutar…", ""), ("-", ""),
    ("Terminal", "wt.exe"), ("Aplicaciones instaladas", "ms-settings:appsfeatures"), ("Administrador de dispositivos", "devmgmt.msc"), ("Administración de discos", "diskmgmt.msc"), ("Conexiones de red", "ms-settings:network"), ("Información del sistema", "ms-settings:about"), ("-", ""),
    ("Bloquear", ""), ("Suspender", ""), ("Cerrar sesión", ""), ("Reiniciar", ""), ("Apagar", ""),
];
pub fn entries() -> impl Iterator<Item = (usize, &'static str)> { LIST.iter().enumerate().map(|(k, e)| (FIRST + k, e.0)) }
pub fn is(c: usize) -> bool { (FIRST..FIRST + LIST.len()).contains(&c) }
pub unsafe fn run(c: usize) {
    let (name, to) = LIST[c - FIRST];
    if !to.is_empty() { shell::open(to); return }
    let sure = |t: &str| MessageBoxW(None, &HSTRING::from(t), w!("Bruma"), MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2 | MB_TOPMOST | MB_SETFOREGROUND) == IDOK;
    let power = |a: &[&str]| { use std::os::windows::process::CommandExt; let _ = std::process::Command::new("shutdown.exe").args(a).creation_flags(0x0800_0000).spawn(); };
    match name {
        "Ejecutar…" => bar::press(&[VK_LWIN, VK_R]),
        "Bloquear" => { let _ = LockWorkStation(); }
        "Suspender" => { std::thread::spawn(|| { privilege(); let _ = SetSuspendState(false, false, false); }); }
        "Cerrar sesión" => if sure("¿Cerrar la sesión? Guarda tu trabajo antes de seguir.") { power(&["/l"]) },
        "Reiniciar" => if sure("¿Reiniciar el PC? Guarda tu trabajo antes de seguir.") { power(&["/r", "/t", "0"]) },
        "Apagar" => if sure("¿Apagar el PC? Guarda tu trabajo antes de seguir.") { power(&["/s", "/t", "0"]) },
        _ => {}
    }
}
fn privilege() { unsafe {
    let mut t = HANDLE::default();
    if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut t).is_err() { return }
    let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
    p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
    if LookupPrivilegeValueW(None, w!("SeShutdownPrivilege"), &mut p.Privileges[0].Luid).is_ok() { let _ = AdjustTokenPrivileges(t, false, Some(&p), 0, None, None); }
    let _ = CloseHandle(t);
} }
/// ¿Es este proceso la app? Con ruta completa exige la misma ruta; así no se toca otro programa de igual nombre.
fn same(exe: &str, id: &str) -> bool {
    if exe.contains(['\\', '/']) || exe.starts_with("shell:") { exe == id } else { !exe.is_empty() && exe == shell::file_name(id) }
}
/// Procesos de una app. El Explorador (que es también el escritorio) y Bruma quedan fuera.
pub fn processes(exe: &str) -> Vec<u32> { unsafe {
    if exe.is_empty() || shell::file_name(exe) == "explorer.exe" || exe.contains("::") || exe.starts_with("bruma:") { return vec![] }
    let (mut v, mut n) = (vec![0u32; 4096], 0u32);
    if EnumProcesses(v.as_mut_ptr(), (v.len() * 4) as u32, &mut n).is_err() { return vec![] }
    v.truncate(n as usize / 4);
    v.retain(|&p| p > 4 && p != GetCurrentProcessId() && shell::process_id(p).is_some_and(|i| same(exe, &i.to_lowercase())));
    v
} }
pub unsafe fn kill(exe: &str) {
    for p in processes(exe) { if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, p) { let _ = TerminateProcess(h, 1); let _ = CloseHandle(h); } }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn solo_la_misma_app() {
        assert!(same(r"c:\a\x.exe", r"c:\a\x.exe") && !same(r"c:\a\x.exe", r"c:\b\x.exe"));
        assert!(same("discord.exe", r"c:\d\app-1\discord.exe") && !same("", r"c:\x.exe"));
        assert!(processes(r"c:\windows\explorer.exe").is_empty());
    }
    /// Abre una copia propia de ping.exe con nombre único y comprueba que solo ella termina.
    #[test]
    #[ignore]
    fn finaliza_solo_su_proceso() {
        let mine = std::env::temp_dir().join("bruma-prueba-finalizar.exe");
        let other = std::env::temp_dir().join("bruma-prueba-otra.exe");
        let mut kids: Vec<_> = [&mine, &other].iter().map(|p| {
            std::fs::copy(r"C:\Windows\System32\PING.EXE", p).unwrap();
            std::process::Command::new(p).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap()
        }).collect();
        std::thread::sleep(std::time::Duration::from_millis(400));
        let exe = shell::process_id(kids[0].id()).unwrap().to_lowercase();
        assert_eq!(processes(&exe), [kids[0].id()]);
        unsafe { kill(&exe) }
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(kids[0].try_wait().unwrap().is_some(), "la app sigue abierta");
        assert!(kids[1].try_wait().unwrap().is_none(), "se cerró otra app");
        let _ = kids[1].kill(); let _ = kids[1].wait();
        for p in [mine, other] { let _ = std::fs::remove_file(p); }
    }
}
