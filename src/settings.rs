//! Ventana "Ajustes de Bruma": tamaños con deslizadores que se aplican en vivo.
use super::*;

pub const SETTINGS: isize = -8;
const W: f32 = 420.0;
const HT: f32 = 654.0;
/// Título, mínimo, máximo, paso y si se muestra como porcentaje.
const ROWS: [(&str, f32, f32, f32, bool); 7] = [
    ("Tamaño del dock", 20.0, 64.0, 1.0, false),
    ("Ampliación al pasar el cursor", 1.0, 2.0, 0.05, true),
    ("Barra superior", 0.8, 1.4, 0.05, true),
    ("Iconos de las cajas", 28.0, 72.0, 2.0, false),
    ("Widgets", 0.7, 1.3, 0.05, true),
    ("Transparencia del vidrio", 0.3, 0.95, 0.01, true),
    ("Transparencia de las carpetas abiertas", 0.0, 0.4, 0.02, true),
];
const N: usize = ROWS.len();
const FIXED: usize = 7;
const ICONS_OFF: usize = 8;
const RESET: usize = 9;
const DONE_B: usize = 10;
const CLOSE: usize = 11;
/// Primer cuadro de tema.
const THEME: usize = 12;
const LAST: usize = THEME + theme::THEMES.len() - 1;
enum Drag { Row(usize), Move(i32, i32) }
pub struct Settings { pub hwnd: HWND, glass: Glass, hover: Option<usize>, drag: Option<Drag>, x: i32, y: i32, from: (f32, Vec<(isize, f32, f32)>) }

impl Settings {
    pub fn tint(&self, c: Rgb) { self.glass.tint(c) }
    /// La ventana de ajustes queda por delante de los paneles.
    pub fn front(&self) { unsafe { for h in [self.glass.hwnd, self.hwnd] { let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } } }
}
fn spot(i: usize) -> windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
    match i {
        0..N => rc(20.0, 122.0 + i as f32 * 54.0, W - 40.0, 48.0),
        FIXED | ICONS_OFF => rc(12.0, 506.0 + (i - FIXED) as f32 * 40.0, W - 24.0, 38.0),
        RESET => rc(20.0, 598.0, 184.0, 40.0),
        DONE_B => rc(216.0, 598.0, 184.0, 40.0),
        THEME..=LAST => rc(20.0 + (i - THEME) as f32 * 77.5, 52.0, 70.0, 58.0),
        _ => rc(W - 44.0, 12.0, 32.0, 32.0),
    }
}
fn at(x: f32, y: f32) -> Option<usize> { (0..=LAST).find(|&i| { let r = spot(i); x >= r.left && x < r.right && y >= r.top && y < r.bottom }) }
fn snap(v: f32, i: usize) -> f32 { let (_, lo, hi, step, _) = ROWS[i]; (((v / step).round() * step * 100.0).round() / 100.0).clamp(lo, hi) }
/// Valor del deslizador para una posición horizontal, ajustado al paso.
fn value(i: usize, x: f32) -> f32 {
    let (_, lo, hi, ..) = ROWS[i];
    let r = spot(i);
    let t = ((x - r.left - 2.0) / (r.right - r.left - 4.0)).clamp(0.0, 1.0);
    snap(lo + t * (hi - lo), i)
}

impl App {
    pub fn open_settings(&mut self) { unsafe {
        if let Some(s) = &self.settings { let _ = SetForegroundWindow(s.hwnd); return }
        let Ok(glass) = Glass::new(&self.comp, w!("BrumaVidrio"), true) else { return };
        glass.tint(self.accent);
        let Ok(hwnd) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("BrumaPanel"), w!("Ajustes de Bruma"), WS_POPUP, 0, 0, 10, 10, None, None, None, None) else { return };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, SETTINGS);
        let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - self.px(W)) / 2, (GetSystemMetrics(SM_CYSCREEN) - self.px(HT)) / 2);
        self.settings = Some(Settings { hwnd, glass, hover: None, drag: None, x, y, from: (1.0, vec![]) });
        self.paint_settings();
        let s = self.settings.as_ref().unwrap();
        let _ = ShowWindow(s.glass.hwnd, SW_SHOWNOACTIVATE);
        activate_window(hwnd);
        self.fg = hwnd.0 as isize;
        self.keep_level();
        self.set_show(true); // el dock queda a la vista para ver los cambios
    } }
    pub fn close_settings(&mut self) { if let Some(s) = self.settings.take() { unsafe { let _ = DestroyWindow(s.hwnd); } self.g.trim(); self.save(); self.tick() } }
    fn setting(&self, i: usize) -> f32 { let c = &self.cfg; [c.icon, c.zoom, c.bar_k, c.box_icon, c.widget_k, c.clear, ((1.0 - c.explorer_alpha as f32 / 255.0) * 50.0).round() / 50.0][i] }
    pub fn paint_settings(&mut self) {
        let vals: Vec<f32> = (0..N).map(|i| self.setting(i)).collect();
        let (sc, ac) = (self.g.scale, self.accent);
        let Some(s) = &self.settings else { return };
        let (pw, ph) = ((W * sc) as i32, (HT * sc) as i32);
        let g = &mut self.g;
        if !g.begin(pw, ph) { return }
        let all = rc(0.0, 0.0, W, HT);
        let rad = g.rad;
        g.fill(all, rad, VEIL, 0.42);
        g.rim(all, rad);
        g.text("Ajustes de Bruma", rc(20.0, 12.0, 300.0, 32.0), 17.0, 600, Al::L, WHITE, 0.97);
        if s.hover == Some(CLOSE) { g.fill(spot(CLOSE), 9.0, WHITE, 0.14) }
        g.text("\u{E8BB}", spot(CLOSE), 11.0, ICONS, Al::C, WHITE, 0.85);
        for (k, t) in theme::THEMES.iter().enumerate() {
            let (r, sel) = (spot(THEME + k), self.cfg.theme == t.id);
            let b = rc(r.left, r.top, 70.0, 36.0);
            g.fill(b, 10.0, t.glass.unwrap_or(self.base), if t.glass.is_some() { 1.0 } else { 0.4 });
            g.fill(rc(r.left + 10.0, r.top + 10.0, 26.0, 3.5), 1.7, if t.id == "nieve" { t.ink } else { PAPER }, 0.95);
            g.fill(rc(r.left + 10.0, r.top + 19.0, 16.0, 7.0), 3.5, t.accent.unwrap_or(self.base), 1.0);
            g.frame(b, 10.0, if sel { 2.6 } else { 1.0 }, if sel { ac } else { WHITE }, if sel { 1.0 } else if s.hover == Some(THEME + k) { 0.6 } else { 0.25 });
            g.text(t.name, rc(r.left, r.top + 38.0, 70.0, 18.0), 12.0, if sel { 600 } else { 400 }, Al::C, WHITE, if sel { 0.97 } else { 0.8 });
        }
        for (i, (name, lo, hi, _, pct)) in ROWS.iter().enumerate() {
            let r = spot(i);
            let on = s.hover == Some(i) || matches!(s.drag, Some(Drag::Row(k)) if k == i);
            g.text(name, rc(r.left, r.top, 280.0, 20.0), 13.0, 600, Al::L, WHITE, 0.94);
            let v = vals[i];
            let label = if *pct { format!("{:.0} %", v * 100.0) } else { format!("{v:.0} px") };
            g.text(&label, rc(r.right - 90.0, r.top, 90.0, 20.0), 12.5, 500, Al::R, WHITE, 0.8);
            let t = (v - lo) / (hi - lo);
            for k in 0..60 {
                let p = k as f32 / 59.0;
                let x = r.left + 2.0 + p * (r.right - r.left - 4.0);
                let here = k == (t * 59.0).round() as i32;
                let (c, a) = if here { (WHITE, 1.0) } else if p < t { (ac, 1.0) } else { (WHITE, if on { 0.30 } else { 0.18 }) };
                g.line(x, r.top + if here { 23.0 } else { 27.0 }, x, r.top + if here { 45.0 } else { 41.0 }, if here { 3.4 } else { 2.4 }, c, a);
            }
        }
        for (i, name, on) in [(FIXED, "Dock siempre visible", self.cfg.dock_fixed), (ICONS_OFF, "Ocultar iconos repetidos del escritorio", self.cfg.hide_icons)] {
            let r = spot(i);
            if s.hover == Some(i) { g.fill(r, 11.0, WHITE, 0.08) }
            g.text(name, rc(r.left + 8.0, r.top, 310.0, 38.0), 13.0, 600, Al::L, WHITE, 0.94);
            let x = r.right - 48.0;
            g.fill(rc(x, r.top + 8.0, 40.0, 22.0), 11.0, if on { ac } else { WHITE }, if on { 1.0 } else { 0.2 });
            g.fill(rc(if on { x + 21.0 } else { x + 3.0 }, r.top + 11.0, 16.0, 16.0), 8.0, PAPER, 1.0);
        }
        for (i, name) in [(RESET, "Restablecer tamaños"), (DONE_B, "Listo")] {
            g.fill(spot(i), 12.0, WHITE, if s.hover == Some(i) { 0.2 } else { 0.09 });
            g.text(name, spot(i), 13.0, 600, Al::C, WHITE, 0.95);
        }
        g.end(s.hwnd, s.x, s.y, 1.0);
        let m = MARGIN as f32;
        s.glass.panel(m, m, pw as f32, ph as f32, rad * sc);
        unsafe { let _ = SetWindowPos(s.glass.hwnd, None, s.x - MARGIN, s.y - MARGIN, pw + 2 * MARGIN, ph + 2 * MARGIN, SWP_NOZORDER | SWP_NOACTIVATE); }
    }
    /// Recuerda dónde están los widgets, para escalar el grupo sin que se pisen entre sí.
    fn mark(&mut self) {
        let v = self.panels.iter().filter(|p| !matches!(p.kind, Kind::Box(_) | Kind::Loose(_))).map(|p| (p.id, p.x, p.y)).collect();
        let k = self.cfg.widget_k;
        if let Some(s) = &mut self.settings { s.from = (k, v) }
    }
    fn set(&mut self, i: usize, v: f32) {
        if self.setting(i) == v { return }
        match i {
            0 => { self.cfg.icon = v; self.size_dock(); self.paint_dock() }
            1 => {
                self.cfg.zoom = v;
                self.size_dock();
                if let Some(d) = &mut self.dock { d.amp = 1.0; d.mouse = d.w / 2.0 } // muestra de la ampliación
                self.paint_dock();
            }
            2 => { self.cfg.bar_k = v; self.paint_bar() }
            3 => {
                self.cfg.box_icon = v;
                for i in 0..self.panels.len() {
                    if matches!(self.panels[i].kind, Kind::Loose(_)) { (self.panels[i].w, self.panels[i].h) = desk::loose_size(v); self.place(i) }
                    if matches!(self.panels[i].kind, Kind::Box(_) | Kind::Loose(_)) { self.paint(i) }
                }
            }
            4 => self.zoom_widgets(v),
            5 => { self.cfg.clear = v; self.retint() }
            _ => { self.cfg.explorer_alpha = ((1.0 - v) * 255.0).round() as u8; self.explorer(self.cfg.explorer_alpha) }
        }
        self.paint_settings();
    }
    fn zoom_widgets(&mut self, v: f32) {
        let Some((k0, from)) = self.settings.as_ref().map(|s| s.from.clone()) else { return };
        self.cfg.widget_k = v;
        // El grupo crece desde su esquina superior más cercana al borde de la pantalla.
        let width = 300.0 * k0;
        let (l, r) = from.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1 + width)));
        let top = from.iter().fold(f32::MAX, |a, p| a.min(p.2));
        let mid = (self.work.left + self.work.right) as f32 / 2.0 / self.g.scale;
        let ax = if (l + r) / 2.0 > mid { r } else { l };
        let q = v / k0;
        for (id, x, y) in from {
            let Some(i) = self.index(id) else { continue };
            let p = &mut self.panels[i];
            (p.w, p.h) = (300.0 * v, widget_h(&p.kind) * v);
            (p.x, p.y) = (ax + (x - ax) * q, top + (y - top) * q);
            self.place(i);
            self.paint(i);
        }
    }
    fn commit(&mut self, i: usize) {
        if i == 2 { self.reserve() }
        if i == 3 { for i in 0..self.panels.len() { if let Kind::Box(b) = &mut self.panels[i].kind { for it in &mut b.items { it.asked = false } self.paint(i) } else if let Kind::Loose(t) = &mut self.panels[i].kind { t.asked = false; self.paint(i) } } }
        self.start_anim();
        self.save();
    }
}

pub unsafe fn settings_proc(a: &mut App, h: HWND, m: u32, w: WPARAM, l: LPARAM, x: f32, y: f32) -> LRESULT {
    let Some(s) = &mut a.settings else { return DefWindowProcW(h, m, w, l) };
    if s.hwnd != h { return DefWindowProcW(h, m, w, l) }
    match m {
        WM_KEYDOWN if w.0 as u16 == VK_ESCAPE.0 => a.close_settings(),
        WM_MOUSEMOVE => match s.drag {
            Some(Drag::Row(i)) => a.set(i, value(i, x)),
            Some(Drag::Move(ox, oy)) => {
                let mut c = POINT::default();
                let _ = GetCursorPos(&mut c);
                (s.x, s.y) = (c.x - ox, (c.y - oy).max(0));
                a.paint_settings();
            }
            None => { let k = at(x, y); if s.hover != k { s.hover = k; a.paint_settings() } }
        },
        WM_MOUSELEAVE => { s.hover = None; a.paint_settings() }
        WM_LBUTTONDOWN => match at(x, y) {
            Some(i) if i < N => { s.drag = Some(Drag::Row(i)); grab(h); a.mark(); a.set(i, value(i, x)) }
            Some(_) => {}
            None => { let mut c = POINT::default(); let _ = GetCursorPos(&mut c); s.drag = Some(Drag::Move(c.x - s.x, c.y - s.y)); grab(h); }
        },
        WM_CAPTURECHANGED => if let Some(Drag::Row(i)) = s.drag.take() { a.commit(i) },
        WM_LBUTTONUP => {
            if let Some(d) = s.drag.take() { let _ = ReleaseCapture(); if let Drag::Row(i) = d { a.commit(i) } return LRESULT(0) }
            match at(x, y) {
                Some(FIXED) => { a.cfg.dock_fixed = !a.cfg.dock_fixed; a.save(); a.paint_settings() }
                Some(ICONS_OFF) => { a.cfg.hide_icons = !a.cfg.hide_icons; a.redeal(); a.save(); a.paint_settings() }
                Some(RESET) => { a.mark(); let d = Config::default(); for (i, v) in [d.icon, d.zoom, d.bar_k, d.box_icon, d.widget_k, d.clear, 0.18].into_iter().enumerate() { a.set(i, v); a.commit(i) } }
                Some(i @ THEME..=LAST) => a.set_theme(theme::THEMES[i - THEME].id),
                Some(DONE_B | CLOSE) => a.close_settings(),
                _ => {}
            }
        }
        WM_MOUSEWHEEL => {
            // La rueda llega con coordenadas de pantalla: se usa la fila ya resaltada.
            if let Some(i) = s.hover.filter(|&i| i < N) {
                let step = ROWS[i].3;
                a.mark();
                let v = a.setting(i) + if ((w.0 >> 16) as i16) > 0 { step } else { -step };
                a.set(i, snap(v, i));
                a.commit(i);
            }
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deslizador_en_rango() {
        for i in 0..N {
            let (r, (_, lo, hi, ..)) = (spot(i), ROWS[i]);
            assert!((value(i, r.left - 50.0) - lo).abs() < 0.001 && (value(i, r.right + 50.0) - hi).abs() < 0.001);
        }
        assert_eq!(at(30.0, 130.0), Some(0));
        assert_eq!(at(200.0, 20.0), None);
    }
}
