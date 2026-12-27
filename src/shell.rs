//! Consultas a Windows: iconos, accesos directos, ventanas abiertas y color del fondo.
use crate::gfx::{bmi, Rgb};
use std::os::windows::process::CommandExt;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::Storage::Xps::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Pixels { pub px: Vec<u8>, pub w: u32, pub h: u32 }

pub fn icon(path: &str, size: i32, plain: bool) -> Option<Pixels> { unsafe {
    let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
    // Los archivos que solo están en la nube no se descargan para sacar una miniatura.
    let at = if path.starts_with("shell:") { 0 } else { GetFileAttributesW(&HSTRING::from(path)) };
    let cloud = at != u32::MAX && at & (0x1000 | 0x40000 | 0x400000) != 0;
    let hb = f.GetImage(SIZE { cx: size, cy: size }, if cloud || plain { SIIGBF_ICONONLY } else { SIIGBF_RESIZETOFIT }).ok()?;
    let mut b = BITMAP::default();
    GetObjectW(hb.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _));
    let (w, h) = (b.bmWidth, b.bmHeight.abs());
    let mut px = vec![0u8; (w * h * 4).max(0) as usize];
    let dc = CreateCompatibleDC(None);
    let n = GetDIBits(dc, hb, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bmi(w, h), DIB_RGB_COLORS);
    let _ = DeleteDC(dc);
    let _ = DeleteObject(hb.into());
    if n == 0 { return None }
    if px.chunks_exact(4).all(|p| p[3] == 0) { px.chunks_exact_mut(4).for_each(|p| p[3] = 255) }
    // Algunos iconos llegan sin premultiplicar y dejarían bordes dentados.
    if px.chunks_exact(4).any(|p| p[0].max(p[1]).max(p[2]) > p[3]) {
        px.chunks_exact_mut(4).for_each(|p| { let a = p[3] as u32; for c in &mut p[..3] { *c = (*c as u32 * a / 255) as u8 } });
    }
    Some(Pixels { px, w: w as u32, h: h as u32 })
} }

/// Color más representativo: promedio ponderado por saturación, llevado a un brillo legible.
pub fn vivid(px: &[u8]) -> Option<Rgb> {
    let mut bins = [[0f32; 4]; 12];
    for p in px.chunks_exact(4) {
        if p[3] < 128 { continue }
        let (b, g, r) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let d = mx - mn;
        if d < 0.12 { continue }
        let hue = if mx == r { ((g - b) / d).rem_euclid(6.0) } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
        let bin = &mut bins[((hue * 2.0) as usize).min(11)];
        let w = d * d;
        bin[0] += r * w; bin[1] += g * w; bin[2] += b * w; bin[3] += w;
    }
    let b = bins.iter().max_by(|a, b| a[3].total_cmp(&b[3]))?;
    if b[3] < 0.5 { return None }
    let c = [b[0] / b[3], b[1] / b[3], b[2] / b[3]];
    let m = c[0].max(c[1]).max(c[2]);
    Some(c.map(|v| (v / m * 0.95 + 0.08).min(1.0)))
}

pub fn desktop_color() -> Option<Rgb> { unsafe {
    let h = FindWindowW(if cfg!(feature = "demo") { w!("BrumaFondo") } else { w!("Progman") }, None).ok()?;
    let mut r = RECT::default();
    GetClientRect(h, &mut r).ok()?;
    let (w, ht) = (r.right, r.bottom);
    if w <= 0 || ht <= 0 { return None }
    let (a, b) = (CreateCompatibleDC(None), CreateCompatibleDC(None));
    let (mut p1, mut p2) = (std::ptr::null_mut(), std::ptr::null_mut());
    let big = CreateDIBSection(None, &bmi(w, ht), DIB_RGB_COLORS, &mut p1, None, 0).ok()?;
    let small = CreateDIBSection(None, &bmi(96, 54), DIB_RGB_COLORS, &mut p2, None, 0).ok()?;
    let (o1, o2) = (SelectObject(a, big.into()), SelectObject(b, small.into()));
    let ok = PrintWindow(h, a, PRINT_WINDOW_FLAGS(2)).as_bool();
    SetStretchBltMode(b, HALFTONE);
    let _ = StretchBlt(b, 0, 0, 96, 54, Some(a), 0, 0, w, ht, SRCCOPY);
    let _ = GdiFlush();
    let mut v = std::slice::from_raw_parts(p2 as *const u8, 96 * 54 * 4).to_vec();
    v.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    SelectObject(a, o1); SelectObject(b, o2);
    let _ = DeleteObject(big.into()); let _ = DeleteObject(small.into());
    let _ = DeleteDC(a); let _ = DeleteDC(b);
    if ok { vivid(&v) } else { None }
} }

fn s(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]) }

/// Ejecutable real al que apunta un acceso directo (en minúsculas).
pub fn target(path: &str) -> String { unsafe {
    let low = path.to_lowercase();
    if !low.ends_with(".lnk") { return low }
    let go = || -> Result<String> {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.cast::<IPersistFile>()?.Load(&HSTRING::from(path), STGM_READ)?;
        let (mut p, mut a) = ([0u16; 520], [0u16; 1024]);
        l.GetPath(&mut p, std::ptr::null_mut(), 0)?;
        l.GetArguments(&mut a)?;
        let (p, a) = (s(&p).to_lowercase(), s(&a).to_lowercase());
        // Lanzadores tipo Discord: Update.exe --processStart Discord.exe
        if let Some((_, r)) = a.split_once("processstart") {
            if let Some(e) = r.trim_start_matches([' ', '=', '"']).split([' ', '"']).next() { if e.ends_with(".exe") { return Ok(e.into()) } }
        }
        Ok(p)
    };
    go().unwrap_or_default()
} }
/// Crea (o reemplaza) un acceso directo a este programa.
pub fn make_link(lnk: &str, exe: &std::path::Path) -> Result<()> { unsafe {
    let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    let e = HSTRING::from(exe);
    l.SetPath(&e)?;
    if let Some(d) = exe.parent() { l.SetWorkingDirectory(&HSTRING::from(d))? }
    l.SetIconLocation(&e, 0)?;
    l.SetDescription(w!("Dock, cajas y widgets de vidrio"))?;
    l.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk), true)
} }
pub fn file_name(p: &str) -> &str { p.rsplit(['\\', '/']).next().unwrap_or(p) }
pub fn same_app(pin: &str, win: &str) -> bool { !pin.is_empty() && (pin == win || file_name(pin) == file_name(win)) }

pub fn class_of(h: HWND) -> String { unsafe { let mut b = [0u16; 128]; let n = GetClassNameW(h, &mut b); String::from_utf16_lossy(&b[..n.max(0) as usize]) } }
pub fn is_desktop(h: HWND) -> bool { matches!(class_of(h).as_str(), "Progman" | "WorkerW" | "BrumaFondo") }

unsafe extern "system" fn push(h: HWND, l: LPARAM) -> BOOL { (*(l.0 as *mut Vec<HWND>)).push(h); BOOL(1) }
pub fn top_windows() -> Vec<HWND> { unsafe { let mut v = vec![]; let _ = EnumWindows(Some(push), LPARAM(&mut v as *mut Vec<HWND> as isize)); v } }

/// Ventanas que un usuario consideraría "aplicaciones abiertas".
pub fn is_app_window(h: HWND) -> bool { unsafe {
    if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 { return false }
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TOOLWINDOW.0 != 0 { return false }
    if ex & WS_EX_APPWINDOW.0 == 0 && GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) { return false }
    let mut cl = 0u32;
    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cl as *mut _ as _, 4);
    cl == 0 && !matches!(class_of(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
} }
/// Identificador de la app: ruta del .exe, o shell:AppsFolder\... para apps de la Tienda.
pub fn app_of(h: HWND) -> Option<String> { unsafe {
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == 0 || pid == GetCurrentProcessId() { return None }
    let path = process_id(pid)?;
    if file_name(&path).eq_ignore_ascii_case("ApplicationFrameHost.exe") {
        let ps: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let k = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
        let id = ps.GetValue(&k).ok()?.to_string();
        return if id.is_empty() { None } else { Some(format!("shell:AppsFolder\\{id}")) };
    }
    Some(path)
} }
/// Transparencia de una carpeta. Se marca la ventana para poder devolverla a su estado normal.
pub fn folder_alpha(h: HWND, alpha: u8) { unsafe {
    let tag = w!("BrumaTransparencia");
    let (cur, ex) = (GetPropW(h, tag).0 as usize, GetWindowLongPtrW(h, GWL_EXSTYLE));
    if cur == alpha as usize || (cur == 0 && ex as u32 & WS_EX_LAYERED.0 != 0) { return }
    SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
    if SetLayeredWindowAttributes(h, COLORREF(0), alpha, LWA_ALPHA).is_ok() { let _ = SetPropW(h, tag, Some(HANDLE(alpha as usize as _))); }
} }
pub fn restore_folders() { unsafe {
    let tag = w!("BrumaTransparencia");
    for h in top_windows() {
        if class_of(h) != "CabinetWClass" || GetPropW(h, tag).is_invalid() { continue }
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
        SetWindowLongPtrW(h, GWL_EXSTYLE, GetWindowLongPtrW(h, GWL_EXSTYLE) & !(WS_EX_LAYERED.0 as isize));
        let _ = RemovePropW(h, tag);
    }
} }
/// Ruta del .exe de un proceso, o su identificador si es una app de la Tienda.
pub fn process_id(pid: u32) -> Option<String> { unsafe {
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let (mut b, mut n) = ([0u16; 1024], 1024u32);
    let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
    // Las apps de la Tienda (WhatsApp, Claude…) se identifican por su paquete, no por la ruta del .exe.
    let (mut id, mut len) = ([0u16; 256], 256u32);
    let store = GetApplicationUserModelId(p, &mut len, Some(PWSTR(id.as_mut_ptr()))) == ERROR_SUCCESS;
    let _ = CloseHandle(p);
    if store { return Some(format!("shell:AppsFolder\\{}", s(&id))) }
    r.ok()?;
    Some(String::from_utf16_lossy(&b[..n as usize]))
} }
pub fn title(h: HWND) -> String { unsafe { let mut b = [0u16; 256]; let n = GetWindowTextW(h, &mut b); String::from_utf16_lossy(&b[..n.max(0) as usize]) } }

/// Nombre visible de una app de la Tienda.
pub fn store_name(path: &str) -> Option<String> { unsafe {
    let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
    let p = i.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
    let r = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as _));
    r
} }
/// Apps de la Tienda ancladas a la barra de tareas: Windows las guarda en el registro, no como accesos directos.
pub fn store_pins() -> Vec<String> { unsafe {
    let (k, v) = (w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband"), w!("Favorites"));
    let mut n = 0u32;
    if RegGetValueW(HKEY_CURRENT_USER, k, v, RRF_RT_REG_BINARY, None, None, Some(&mut n)).is_err() { return vec![] }
    let mut b = vec![0u8; n as usize];
    if RegGetValueW(HKEY_CURRENT_USER, k, v, RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr() as _), Some(&mut n)).is_err() { return vec![] }
    store_ids(&b)
} }
fn store_ids(b: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for off in 0..2 {
        let u: Vec<u16> = b.get(off..).unwrap_or(&[]).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        for t in String::from_utf16_lossy(&u).split(|c: char| !(c.is_ascii_alphanumeric() || ".-_!".contains(c))) {
            let Some((pack, app)) = t.split_once('!') else { continue };
            let ok = pack.rsplit_once('_').is_some_and(|(n, h)| !n.is_empty() && h.len() == 13) && !app.is_empty();
            let t = format!("shell:AppsFolder\\{t}");
            if ok && !out.contains(&t) { out.push(t) }
        }
    }
    out
}
pub fn open(path: &str) {
    let p = HSTRING::from(path);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteW(None, None, &p, None, None, SW_SHOWNORMAL);
        CoUninitialize();
    });
}
pub fn reveal(path: &str) { let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn(); }

/// Diálogo de selección. Corre en un proceso aparte para que su memoria se libere al cerrarse.
pub fn pick(folder: bool) -> Option<String> { unsafe {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    let mut o = d.GetOptions().ok()? | FOS_FORCEFILESYSTEM;
    if folder { o |= FOS_PICKFOLDERS } else { o |= FOS_NODEREFERENCELINKS }
    let _ = d.SetOptions(o);
    let _ = d.SetTitle(if folder { w!("Elige la carpeta que mostrará la caja") } else { w!("Elige una app o acceso directo") });
    d.Show(None).ok()?;
    let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let r = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as _));
    r
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anclajes_de_la_tienda() {
        let mut b = vec![7u8, 0, 1];
        for c in "\u{1}5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App\0basura!x\0".encode_utf16() { b.extend(c.to_le_bytes()) }
        assert_eq!(store_ids(&b), [r"shell:AppsFolder\5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"]);
        assert!(store_ids(&[]).is_empty());
    }
    #[test]
    fn apps_iguales() {
        assert!(same_app("discord.exe", r"c:\u\app-1\discord.exe"));
        assert!(!same_app("", r"c:\x.exe"));
        assert!(!same_app(r"c:\a.exe", r"c:\b.exe"));
    }
    #[test]
    fn color_vivo() {
        let v: Vec<u8> = [200u8, 40, 20, 255].repeat(50);
        let c = vivid(&v).unwrap();
        assert!(c[2] > c[0] && c[2] > c[1]);
        assert!(vivid(&[90u8, 90, 90, 255].repeat(50)).is_none());
    }
}
