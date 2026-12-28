//! Ventana del buscador. Solo existe mientras está abierta.
use super::*;
use crate::search::{Hit, Sort, GEN};
use std::sync::atomic::Ordering;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;

pub const SEARCH: isize = -5;
const W: f32 = 660.0;
const BAR: f32 = 62.0;
const ROW: f32 = 44.0;
const LABEL: f32 = 28.0;
pub const KEYS: [(&str, u32, u32); 3] = [("Ctrl+Alt+B", MOD_CONTROL.0 | MOD_ALT.0, 0x42), ("Alt+Espacio", MOD_ALT.0, 0x20), ("Ctrl+Espacio", MOD_CONTROL.0, 0x20)];
pub static FOUND: Mutex<Option<(u32, Option<Vec<Hit>>)>> = Mutex::new(None);

pub struct Finder { pub hwnd: HWND, glass: Glass, text: Vec<char>, at: usize, city: bool, all: bool, hits: Vec<Hit>, sel: usize, icons: HashMap<String, ID2D1Bitmap>, prev: HWND, state: State, mouse: (i32, i32) }
#[derive(PartialEq)]
enum State { Idle, Busy, Done, NoIndex }

/// Filas con su posición vertical, y altura total.
fn rows(h: &[Hit]) -> (Vec<f32>, f32) {
    let (mut y, mut v, mut last) = (BAR + 4.0, vec![], None);
    for i in h { let app = i.sort == Sort::App; if last != Some(app) { y += LABEL; last = Some(app) } v.push(y); y += ROW }
    (v, y + 10.0)
}

impl App {
    pub fn hotkey(&mut self) { unsafe {
        let _ = UnregisterHotKey(Some(self.ctrl), 1);
        let (_, m, k) = KEYS[self.cfg.hotkey as usize % 3];
        self.key_ok = RegisterHotKey(Some(self.ctrl), 1, HOT_KEY_MODIFIERS(m) | MOD_NOREPEAT, k).is_ok();
        let _ = UnregisterHotKey(Some(self.ctrl), 2);
        let _ = RegisterHotKey(Some(self.ctrl), 2, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x56); // Ctrl+Alt+V: ventanas
    } }
    /// Actualiza el índice en otro proceso si falta o tiene más de 5 minutos.
    pub fn reindex(&mut self) {
        use std::os::windows::process::CommandExt;
        if let Some(c) = &mut self.indexer { if matches!(c.try_wait(), Ok(None)) { return } }
        let fresh = std::fs::metadata(search::index_file()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() < 300);
        if fresh { return }
        const BELOW_NORMAL: u32 = 0x4000;
        self.indexer = std::env::current_exe().ok().and_then(|e| std::process::Command::new(e).arg("--indexar").creation_flags(BELOW_NORMAL).spawn().ok());
    }
    /// La misma ventana, para elegir la ciudad del clima.
    pub fn open_city(&mut self) {
        if self.finder.is_some() { self.close_search(false) }
        self.toggle_search();
        if let Some(f) = &mut self.finder { f.city = true }
        self.paint_search();
    }
    /// Pregunta por la ciudad cuando se deja de escribir un momento.
    pub fn ask_city(&mut self) {
        let Some(f) = self.finder.as_ref().filter(|f| f.city) else { return };
        let q: String = f.text.iter().collect();
        if q.trim().chars().count() > 1 { weather::search_city(q.trim().into(), GEN.load(Ordering::Relaxed), self.ctrl.0 as isize) }
    }
    pub fn toggle_search(&mut self) { unsafe {
        if self.finder.is_some() { self.close_search(true); return }
        let prev = GetForegroundWindow();
        let Ok(glass) = Glass::new(&self.comp, w!("BrumaVidrio"), true) else { return };
        glass.tint(self.accent);
        let Ok(hwnd) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("BrumaPanel"), w!("Buscador de Bruma"), WS_POPUP, 0, 0, 10, 10, None, None, None, None) else { return };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, SEARCH);
        self.finder = Some(Finder { hwnd, glass, text: vec![], at: 0, city: false, all: false, hits: vec![], sel: 0, icons: HashMap::new(), prev, state: State::Idle, mouse: (-1, -1) });
        self.paint_search();
        let f = self.finder.as_ref().unwrap();
        let _ = ShowWindow(f.glass.hwnd, SW_SHOWNOACTIVATE);
        activate_window(hwnd);
        if !DEMO { let _ = SetFocus(Some(hwnd)); self.reindex() }
    } }
    pub fn close_search(&mut self, back: bool) { unsafe {
        let Some(f) = self.finder.take() else { return };
        GEN.fetch_add(1, Ordering::Relaxed);
        if back && !DEMO { let _ = SetForegroundWindow(f.prev); }
        let _ = DestroyWindow(f.hwnd);
        drop(f);
        self.g.trim();
    } }
    fn ask(&mut self) {
        let gen = GEN.fetch_add(1, Ordering::Relaxed) + 1;
        let Some(f) = &mut self.finder else { return };
        let q: String = f.text.iter().collect();
        if q.trim().is_empty() { f.hits.clear(); f.sel = 0; f.state = State::Idle } else { if f.hits.is_empty() { f.state = State::Busy } if f.city { unsafe { SetTimer(Some(self.ctrl), 7, 450, None); } } else { let _ = self.queries.send((gen, q)); } }
        self.paint_search();
    }
    pub fn requery(&mut self) { if self.finder.as_ref().is_some_and(|f| !f.text.is_empty() && !f.city) { self.ask() } }
    pub fn found(&mut self) {
        let Some((gen, r)) = FOUND.lock().unwrap().take() else { return };
        if gen != GEN.load(Ordering::Relaxed) { return }
        let size = self.px(28.0);
        let Some(f) = &mut self.finder else { return };
        f.sel = 0;
        match r { Some(h) => { f.hits = h; f.state = State::Done } None => { f.hits.clear(); f.state = State::NoIndex } }
        if !f.city { for h in &f.hits { if !f.icons.contains_key(&h.path) { let _ = self.jobs.send(Job { id: SEARCH, path: h.path.clone(), size, gen }); } } }
        self.paint_search();
    }
    pub fn search_icon(&mut self, path: &str, b: Option<ID2D1Bitmap>) { if let (Some(f), Some(b)) = (&mut self.finder, b) { f.icons.insert(path.into(), b); } }
    pub fn paint_search(&mut self) {
        let (s, ac, wk) = (self.g.scale, self.accent, self.work);
        let Some(f) = &self.finder else { return };
        let (ys, mut h) = rows(&f.hits);
        let note = match f.state { State::Idle if f.city => "Usa internet: Bruma consulta el clima de esa ciudad en Open-Meteo.", State::NoIndex if f.city => "No hay conexión a internet", State::Idle => "", State::Busy => "Buscando…", State::NoIndex => "Preparando la lista de archivos. Tarda un momento la primera vez.", State::Done => "Sin resultados" };
        if f.hits.is_empty() { h = if note.is_empty() { BAR } else { BAR + 50.0 } }
        let (pw, ph) = ((W * s) as i32, (h * s) as i32);
        let (x, y) = ((wk.left + wk.right - pw) / 2, wk.top + (wk.bottom - wk.top) / 5);
        let g = &mut self.g;
        if !g.begin(pw, ph) { return }
        let all = rc(0.0, 0.0, W, h);
        let rad = g.rad + 2.0;
        g.fill(all, rad, VEIL, 0.30); // Un poco más de contraste: aquí se lee sobre cualquier ventana.
        g.rim(all, rad);
        // Lupa
        g.ring(31.0, 29.0, 7.5, 2.0, ac, 1.0);
        g.line(36.6, 34.6, 42.0, 40.0, 2.4, ac, 1.0);
        let q: String = f.text.iter().collect();
        let cur = g.measure(&f.text[..f.at].iter().collect::<String>(), 21.0, 400);
        let room = W - 84.0;
        let shift = (cur - room + 6.0).max(0.0);
        g.clip(rc(56.0, 8.0, room + 4.0, BAR - 16.0));
        if q.is_empty() { g.text(if f.city { "Escribe tu ciudad" } else { "Buscar apps y archivos" }, rc(58.0, 0.0, room, BAR), 21.0, 400, Al::L, WHITE, 0.45) }
        else {
            if f.all { let w = g.measure(&q, 21.0, 400); g.fill(rc(57.0 - shift, 17.0, w + 3.0, 29.0), 4.0, ac, 0.4) }
            g.text(&q, rc(58.0 - shift, 0.0, 6000.0, BAR), 21.0, 400, Al::L, WHITE, 0.98)
        }
        g.line(59.0 + cur - shift, 19.0, 59.0 + cur - shift, 44.0, 2.0, ac, 1.0);
        g.unclip();
        if h > BAR { g.line(20.0, BAR, W - 20.0, BAR, 1.0, WHITE, 0.12) }
        if f.hits.is_empty() { g.text(note, rc(24.0, BAR, W - 48.0, 48.0), 13.0, 400, Al::L, WHITE, 0.6) }
        let mut last = None;
        for (i, (it, &y)) in f.hits.iter().zip(&ys).enumerate() {
            let app = it.sort == Sort::App;
            if last != Some(app) { last = Some(app); g.text(if f.city { "Ciudades" } else if app { "Aplicaciones" } else { "Carpetas y archivos" }, rc(24.0, y - LABEL + 4.0, 300.0, 22.0), 11.5, 600, Al::L, WHITE, 0.55) }
            if i == f.sel { g.fill(rc(10.0, y, W - 20.0, ROW - 2.0), 12.0, WHITE, 0.14); g.fill(rc(10.0, y + 12.0, 3.0, ROW - 26.0), 1.5, ac, 1.0) }
            match f.icons.get(&it.path) { Some(b) => g.image(b, 22.0, y + 7.0, 28.0, 1.0), None if f.city => g.text("\u{E707}", rc(22.0, y + 7.0, 28.0, 28.0), 17.0, ICONS, Al::C, ac, 1.0), None => g.fill(rc(22.0, y + 7.0, 28.0, 28.0), 7.0, WHITE, 0.10) }
            if app { g.text(&it.name, rc(62.0, y, W - 90.0, ROW - 2.0), 14.0, 500, Al::L, WHITE, 0.96) }
            else {
                g.text(&it.name, rc(62.0, y + 2.0, W - 90.0, 22.0), 13.5, 500, Al::L, WHITE, 0.96);
                g.text(if f.city { it.path.split('\t').next().unwrap_or("") } else if DEMO { "Casa" } else { it.path.rsplit_once('\\').map_or("", |p| p.0) }, rc(62.0, y + 21.0, W - 90.0, 18.0), 11.0, 400, Al::L, WHITE, 0.55);
            }
        }
        g.end(f.hwnd, x, y, 1.0);
        let m = MARGIN as f32;
        f.glass.panel(m, m, pw as f32, ph as f32, rad * s);
        unsafe { let _ = SetWindowPos(f.glass.hwnd, None, x - MARGIN, y - MARGIN, pw + 2 * MARGIN, ph + 2 * MARGIN, SWP_NOZORDER | SWP_NOACTIVATE); }
    }
    fn launch(&mut self, i: usize, folder: bool) {
        let Some(h) = self.finder.as_ref().and_then(|f| f.hits.get(i)).cloned() else { return };
        if self.finder.as_ref().is_some_and(|f| f.city) { self.set_city(&h); self.close_search(true); return }
        // Primero se abre, mientras Bruma aún tiene el foco: así Windows deja que la app nueva pase al frente.
        if folder && h.sort != Sort::App { shell::reveal(&h.path) } else { shell::open(&h.path) }
        self.close_search(false);
    }
}
fn paste(h: HWND) -> String { unsafe {
    if OpenClipboard(Some(h)).is_err() { return String::new() }
    let mut s = String::new();
    if let Ok(d) = GetClipboardData(13) {
        let p = GlobalLock(HGLOBAL(d.0)) as *const u16;
        if !p.is_null() {
            let n = GlobalSize(HGLOBAL(d.0)) / 2;
            let v = std::slice::from_raw_parts(p, n.min(300));
            s = String::from_utf16_lossy(&v[..v.iter().position(|&c| c == 0).unwrap_or(v.len())]);
            let _ = GlobalUnlock(HGLOBAL(d.0));
        }
    }
    let _ = CloseClipboard();
    s
} }

pub unsafe fn proc(a: &mut App, h: HWND, m: u32, w: WPARAM, l: LPARAM, y: f32) -> LRESULT {
    let ctrl = a.ctrl;
    let Some(f) = &mut a.finder else { return DefWindowProcW(h, m, w, l) };
    if f.hwnd != h { return DefWindowProcW(h, m, w, l) }
    let down = |k: VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
    let row = |f: &Finder| rows(&f.hits).0.iter().position(|&r| y >= r && y < r + ROW);
    match m {
        WM_ACTIVATE => if w.0 & 0xffff == 0 { let _ = PostMessageW(Some(ctrl), M_CLOSE, WPARAM(h.0 as usize), LPARAM(0)); },
        WM_CHAR => {
            let c = char::from_u32(w.0 as u32).unwrap_or('\0');
            if c.is_control() || f.text.len() >= 200 { return LRESULT(0) }
            if f.all { f.text.clear(); f.at = 0; f.all = false }
            f.text.insert(f.at, c);
            f.at += 1;
            a.ask();
        }
        WM_KEYDOWN => {
            let k = VIRTUAL_KEY(w.0 as u16);
            let ctl = down(VK_CONTROL) && !down(VK_MENU);
            let n = f.hits.len();
            match k {
                VK_ESCAPE => a.close_search(true),
                VK_RETURN => { let s = f.sel; a.launch(s, ctl) }
                VK_DOWN | VK_TAB if n > 0 => { f.sel = (f.sel + 1) % n; a.paint_search() }
                VK_UP if n > 0 => { f.sel = (f.sel + n - 1) % n; a.paint_search() }
                VK_LEFT => { f.at = if f.all { 0 } else { f.at.saturating_sub(1) }; f.all = false; a.paint_search() }
                VK_RIGHT => { f.at = if f.all { f.text.len() } else { (f.at + 1).min(f.text.len()) }; f.all = false; a.paint_search() }
                VK_HOME => { f.at = 0; f.all = false; a.paint_search() }
                VK_END => { f.at = f.text.len(); f.all = false; a.paint_search() }
                VK_BACK | VK_DELETE => {
                    if f.all { f.text.clear(); f.at = 0; f.all = false }
                    else if k == VK_DELETE { if f.at < f.text.len() { f.text.remove(f.at); } }
                    else {
                        let mut to = f.at.saturating_sub(1);
                        if ctl { while to > 0 && f.text[to] == ' ' { to -= 1 } while to > 0 && f.text[to - 1] != ' ' { to -= 1 } }
                        f.text.drain(to..f.at);
                        f.at = to;
                    }
                    a.ask();
                }
                VK_A if ctl => { f.all = !f.text.is_empty(); f.at = f.text.len(); a.paint_search() }
                VK_V if ctl => {
                    if f.all { f.text.clear(); f.at = 0; f.all = false }
                    for c in paste(h).chars().filter(|c| !c.is_control()) { if f.text.len() < 200 { f.text.insert(f.at, c); f.at += 1 } }
                    a.ask();
                }
                _ => return DefWindowProcW(h, m, w, l),
            }
        }
        WM_MOUSEMOVE => {
            // Solo si el mouse se movió de verdad: que aparezca la lista bajo el cursor no cambia la selección.
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let first = f.mouse == (-1, -1);
            if f.mouse != (p.x, p.y) { f.mouse = (p.x, p.y); if !first { if let Some(i) = row(f) { if i != f.sel { f.sel = i; a.paint_search() } } } }
        }
        WM_LBUTTONUP => if let Some(i) = row(f) { a.launch(i, down(VK_CONTROL)) },
        WM_MOUSEWHEEL => if !f.hits.is_empty() { let n = f.hits.len(); f.sel = if ((w.0 >> 16) as i16) < 0 { (f.sel + 1).min(n - 1) } else { f.sel.saturating_sub(1) }; a.paint_search() },
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
