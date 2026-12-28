//! Solo con `--features demo`: escritorio ficticio para grabar imágenes sin tocar ni mostrar el escritorio real.
use super::*;
static BMP: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Fondo propio (fondo.bmp junto al ejecutable) que tapa toda la pantalla.
pub unsafe fn backdrop(inst: HINSTANCE) -> Result<()> {
    let f = config::file().with_file_name("fondo.bmp");
    let b = LoadImageW(None, &HSTRING::from(f.as_path()), IMAGE_BITMAP, 0, 0, LR_LOADFROMFILE | LR_CREATEDIBSECTION)?;
    BMP.store(b.0 as isize, std::sync::atomic::Ordering::Relaxed);
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("BrumaFondo"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
    let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, w!("BrumaFondo"), w!("Bruma demo"), WS_POPUP | WS_VISIBLE, 0, 0, w, h, None, None, Some(inst), None)?;
    Ok(())
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_MOUSEACTIVATE { return LRESULT(MA_NOACTIVATE as isize) }
    if m == WM_ERASEBKGND { return LRESULT(1) }
    if m != WM_PAINT && m != WM_PRINTCLIENT { return DefWindowProcW(h, m, w, l) }
    let mut p = PAINTSTRUCT::default();
    let dc = if m == WM_PAINT { BeginPaint(h, &mut p) } else { HDC(w.0 as _) };
    let mem = CreateCompatibleDC(None);
    let old = SelectObject(mem, HGDIOBJ(BMP.load(std::sync::atomic::Ordering::Relaxed) as _));
    let _ = BitBlt(dc, 0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), Some(mem), 0, 0, SRCCOPY);
    SelectObject(mem, old);
    let _ = DeleteDC(mem);
    if m == WM_PAINT { let _ = EndPaint(h, &p); }
    LRESULT(0)
}
pub fn status() -> status::Status {
    let o = |i: &str, n: &str| (i.to_string(), n.to_string());
    status::Status { vol: 62, mute: false, mic: Some((45, false)), net: Some((true, "Casa".into())), battery: None,
        outs: vec![o("a", "Altavoces"), o("b", "Auriculares"), o("c", "Monitor")], out: "a".into(), media: Some(("Niebla de la mañana".into(), "Demo".into(), true)) }
}
/// Nivel de sonido inventado, para que las ondas se muevan sin música de verdad.
pub fn level() -> f32 {
    let t = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } as f32 / 1000.0;
    let beat = (1.0 - (t * 1.9).fract()).powi(2);
    (0.18 + 0.62 * beat + 0.3 * (t * 7.3).sin().abs() * (t * 1.1).cos().abs()).min(1.0)
}
/// Solo salen en la vista de ventanas las que el grabador marca; la marca dice de qué icono del dock son.
pub unsafe fn sample(h: HWND) -> usize { GetPropW(h, w!("BrumaMuestra")).0 as usize }
/// Órdenes del grabador: 0 ajustes, 1 buscador, 2 centro de control, 3 soltar el archivo `w` en el punto `l`.
pub unsafe fn act(a: &mut App, k: u32, w: usize, l: isize) {
    match k {
        0 => if a.settings.is_some() { a.close_settings() } else { a.open_settings() },
        1 => a.toggle_search(),
        2 => a.toggle_center(),
        6 => a.toggle_spaces(),
        7 => a.edit_space(false),
        8 => a.set_theme(theme::THEMES[w % 5].id),
        9 => { let id = a.panels.iter().find(|p| matches!(p.kind, Kind::Box(_))).map(|p| p.id); if let Some(id) = id { a.choose(id, w); a.quick_look() } }
        10 => a.new_space(),
        11 => a.go_space(w),
        12 => a.open_city(),
        13 => {
            a.toggle_over();
            // Sin tomar el foco, los títulos quedarían detrás del vidrio.
            if let Some(o) = &a.over { let _ = SetWindowPos(o.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        }
        // El color de acento sale del fondo, cuando ya está pintado.
        14 => a.recolor(true),
        _ => {
            let p = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
            let item = |i: &Panel| match &i.kind { Kind::Box(b) => b.items.get(w).map(|t| t.path.clone()), _ => None };
            // 4 devuelve a la caja el primer archivo suelto.
            let path = if k == 4 { a.cfg.loose.first().map(|x| x.path.clone()) } else { a.panels.iter().find_map(item) };
            let Some(path) = path else { return };
            let h = GetAncestor(WindowFromPoint(p), GA_ROOT);
            desk::drop_here(a, h, &path, true, p)
        }
    }
}
