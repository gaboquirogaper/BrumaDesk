//! Escritorio: iconos sueltos, arrastre de archivos hacia otras apps y vidrio detrás de las ventanas de carpetas.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};

/// Vidrio colocado justo detrás de una ventana del Explorador.
pub struct Behind { h: HWND, glass: Glass, rect: (i32, i32, i32, i32), shown: bool }
static MOVED: AtomicBool = AtomicBool::new(false);
static HERE: AtomicBool = AtomicBool::new(false);

pub unsafe extern "system" fn on_move(_: HWINEVENTHOOK, _: u32, _: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj == 0 && !MOVED.swap(true, Relaxed) { if let Some(a) = app() { let _ = PostMessageW(Some(a.ctrl), M_MOVE, WPARAM(0), LPARAM(0)); } }
}
pub fn loose_size(ic: f32) -> (f32, f32) { ((ic + 44.0).max(84.0), ic + 40.0) }

impl App {
    // ───────── Vidrio de las carpetas ─────────
    pub fn explorer(&mut self, alpha: u8) { unsafe {
        if DEMO { return }
        let wins: Vec<HWND> = if alpha == 255 { vec![] } else { shell::top_windows().into_iter().filter(|&h| shell::class_of(h) == "CabinetWClass" && IsWindowVisible(h).as_bool()).collect() };
        if alpha == 255 { shell::restore_folders() }
        for &h in &wins { shell::folder_alpha(h, alpha) }
        self.behind.retain(|b| wins.contains(&b.h));
        for h in wins {
            if self.behind.iter().any(|b| b.h == h) { continue }
            let Ok(glass) = Glass::new(&self.comp, w!("BrumaVidrio"), false) else { continue };
            glass.flat();
            glass.tint(self.accent);
            self.behind.push(Behind { h, glass, rect: (0, 0, 0, 0), shown: false });
        }
        // Solo se escuchan los movimientos mientras hay carpetas abiertas.
        let mut pids: Vec<u32> = self.behind.iter().map(|b| { let mut p = 0; GetWindowThreadProcessId(b.h, Some(&mut p)); p }).collect();
        pids.sort(); pids.dedup();
        self.hooks.retain(|(p, k)| { let keep = pids.contains(p); if !keep { let _ = UnhookWinEvent(*k); } keep });
        for p in pids { if !self.hooks.iter().any(|x| x.0 == p) { self.hooks.push((p, SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(on_move), p, 0, WINEVENT_OUTOFCONTEXT))) } }
        self.follow();
    } }
    /// Coloca cada vidrio exactamente detrás de su carpeta.
    pub fn follow(&mut self) { unsafe {
        MOVED.store(false, Relaxed);
        let s = self.g.scale;
        for b in &mut self.behind {
            let (mut r, mut cl) = (RECT::default(), 0u32);
            let _ = DwmGetWindowAttribute(b.h, DWMWA_CLOAKED, &mut cl as *mut _ as _, 4);
            let ok = cl == 0 && IsWindowVisible(b.h).as_bool() && !IsIconic(b.h).as_bool() && DwmGetWindowAttribute(b.h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, std::mem::size_of::<RECT>() as u32).is_ok();
            if !ok { if b.shown { b.shown = false; let _ = ShowWindow(b.glass.hwnd, SW_HIDE); } continue }
            let q = (r.left, r.top, r.right - r.left, r.bottom - r.top);
            let below = GetWindow(b.h, GW_HWNDNEXT).is_ok_and(|n| n == b.glass.hwnd);
            if b.shown && below && q == b.rect { continue }
            if (q.2, q.3) != (b.rect.2, b.rect.3) || !b.shown { b.glass.panel(MARGIN as f32, MARGIN as f32, q.2 as f32, q.3 as f32, if IsZoomed(b.h).as_bool() { 0.0 } else { 8.0 * s }) }
            let mut f = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            if below { f |= SWP_NOZORDER }
            let _ = SetWindowPos(b.glass.hwnd, Some(b.h), q.0 - MARGIN, q.1 - MARGIN, q.2 + 2 * MARGIN, q.3 + 2 * MARGIN, f);
            b.rect = q;
            b.shown = true;
        }
    } }
    pub fn retint(&mut self) {
        glass::TINT.store(((1.0 - self.cfg.clear) * 255.0).round() as u8, Relaxed);
        let c = self.accent;
        for p in &self.panels { if let Some(g) = &p.glass { g.tint(c) } }
        for b in &self.behind { b.glass.tint(c) }
        if let Some(d) = &self.dock { d.glass.tint(c) }
        if let Some(b) = &self.bar { b.glass.tint(c) }
        if let Some(s) = &self.settings { s.tint(c) }
    }

    // ───────── Iconos sueltos ─────────
    fn desk_box(&self) -> Option<usize> {
        let d = if DEMO { self.cfg.boxes.first()?.path.clone() } else { known(&FOLDERID_Desktop) };
        self.panels.iter().position(|p| matches!(&p.kind, Kind::Box(b) if b.path.eq_ignore_ascii_case(&d)))
    }
    /// Bruma muestra el escritorio: cada archivo está en la caja o suelto, nunca repetido.
    pub fn own_desktop(&self) -> bool { self.cfg.hide_icons && (DEMO || self.guard.is_some()) && self.desk_box().is_some() }
    pub fn loose_sync(&mut self) {
        let want: Vec<LooseCfg> = if self.own_desktop() { self.cfg.loose.iter().filter(|l| std::path::Path::new(&l.path).exists()).cloned().collect() } else { vec![] };
        for i in (0..self.panels.len()).rev() { if matches!(&self.panels[i].kind, Kind::Loose(t) if !want.iter().any(|l| l.path == t.path)) { self.remove_panel(i) } }
        let (w, h) = loose_size(self.cfg.box_icon);
        for l in want {
            if self.panels.iter().any(|p| matches!(&p.kind, Kind::Loose(t) if t.path == l.path)) { continue }
            let n = shell::file_name(&l.path);
            let low = n.to_lowercase();
            let name = if low.ends_with(".lnk") || low.ends_with(".url") { n[..n.len() - 4].to_string() } else { n.to_string() };
            self.add_panel(Kind::Loose(Item { name, path: l.path, icon: None, asked: false }), l.x, l.y, w, h);
        }
    }
    /// Vuelve a repartir los archivos entre la caja y el escritorio.
    pub fn redeal(&mut self) {
        if !DEMO { self.sync_icons() }
        self.loose_sync();
        if let Some(i) = self.desk_box() { self.reload(i) }
    }
    pub fn unloose(&mut self, path: &str) { self.cfg.loose.retain(|l| l.path != path); self.redeal(); self.save() }
}

/// ¿El cursor está sobre el fondo del escritorio o sobre un panel de Bruma?
unsafe fn ours() -> Option<HWND> {
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let h = GetAncestor(WindowFromPoint(p), GA_ROOT);
    if shell::is_desktop(h) || shell::class_of(h) == "BrumaPanel" { Some(h) } else { None }
}
#[implement(IDropSource)]
struct Source;
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, esc: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT { unsafe {
        if esc.as_bool() { return DRAGDROP_S_CANCEL }
        if keys.0 & MK_LBUTTON.0 != 0 { return S_OK }
        // Sobre el escritorio o Bruma no se copia nada: solo cambia dónde se muestra.
        if ours().is_some() { HERE.store(true, Relaxed); DRAGDROP_S_CANCEL } else { DRAGDROP_S_DROP }
    } }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT { unsafe {
        if ours().is_none() { return DRAGDROP_S_USEDEFAULTCURSORS }
        SetCursor(LoadCursorW(None, IDC_ARROW).ok());
        S_OK
    } }
}
/// Arrastra un archivo desde una caja o desde el escritorio. A otras apps se entrega como copia o enlace, nunca se mueve.
pub unsafe fn drag(id: isize, k: usize) {
    let Some(a) = app() else { return };
    let Some(i) = a.index(id) else { return };
    let (path, home) = match &a.panels[i].kind {
        Kind::Loose(t) => (t.path.clone(), true),
        Kind::Box(b) => match b.items.get(k) { Some(t) => (t.path.clone(), a.own_desktop() && a.desk_box() == Some(i)), None => return },
        _ => return,
    };
    let hwnd = a.panels[i].hwnd;
    HERE.store(false, Relaxed);
    let go = || -> Result<()> {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(&path), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        let src: IDropSource = Source.into();
        SHDoDragDrop(Some(hwnd), &data, &src, DROPEFFECT_COPY | DROPEFFECT_LINK)?;
        Ok(())
    };
    let _ = go();
    // El arrastre procesa mensajes: se vuelve a pedir el estado.
    let Some(a) = app() else { return };
    if !HERE.load(Relaxed) { return }
    let Some(h) = ours() else { return };
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    drop_here(a, h, &path, home, p);
}
/// Suelta `path` sobre el escritorio, la caja del escritorio o el dock.
pub unsafe fn drop_here(a: &mut App, h: HWND, path: &str, home: bool, p: POINT) {
    let to = if shell::is_desktop(h) { 0 } else { GetWindowLongPtrW(h, GWLP_USERDATA) };
    if to == DOCK { add_pin(a, path); return }
    if !home { return }
    let over = a.index(to);
    if over.is_some() && over == a.desk_box() { a.unloose(path); return }
    if to != 0 && !over.is_some_and(|i| matches!(a.panels[i].kind, Kind::Loose(_))) { return }
    let (s, (w, _)) = (a.g.scale, loose_size(a.cfg.box_icon));
    let snap = |v: f32| (v / 10.0).round() * 10.0;
    let (x, y) = (snap(p.x as f32 / s - w / 2.0), snap(p.y as f32 / s - a.cfg.box_icon / 2.0 - 8.0));
    a.cfg.loose.retain(|l| l.path != path);
    a.cfg.loose.push(LooseCfg { x, y, path: path.into() });
    if let Some(i) = a.panels.iter().position(|q| matches!(&q.kind, Kind::Loose(t) if t.path == path)) { (a.panels[i].x, a.panels[i].y) = (x, y); a.place(i); a.paint(i) }
    a.redeal();
    a.save();
}
