//! Vista de ventanas: todas las ventanas abiertas en miniatura, en vivo. Las miniaturas las dibuja Windows, no Bruma.
use super::*;
use windows::Win32::Graphics::Dwm::*;

pub const OVER: isize = -12;
const TOP: f32 = 96.0;
const LABEL: f32 = 32.0;
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cell { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
struct Win { h: HWND, title: String, thumb: isize, from: Cell, to: Cell, small: bool, icon: Option<ID2D1Bitmap>, name: String }
pub struct Over { pub hwnd: HWND, host: HWND, glass: Glass, wins: Vec<Win>, sel: usize, t: f32, cross: bool, prev: HWND }

/// Reparte ventanas de distinta proporción en filas centradas, con el mayor tamaño posible.
pub fn arrange(shapes: &[f32], w: f32, h: f32) -> Vec<Cell> {
    let (n, gap) = (shapes.len(), 28.0);
    let mut best: (f32, Vec<Cell>) = (0.0, vec![]);
    for rows in 1..=n {
        let per = n.div_ceil(rows);
        let groups: Vec<&[f32]> = shapes.chunks(per).collect();
        let r = groups.len() as f32;
        let mut hh = (h - gap * (r - 1.0)) / r - LABEL;
        for g in &groups { hh = hh.min((w - gap * (g.len() as f32 - 1.0)) / g.iter().sum::<f32>()) }
        let hh = hh.min(h * 0.62);
        if hh <= best.0 { continue }
        let mut v = vec![];
        let mut y = (h - r * (hh + LABEL) - gap * (r - 1.0)) / 2.0;
        for g in groups {
            let mut x = (w - g.iter().sum::<f32>() * hh - gap * (g.len() as f32 - 1.0)) / 2.0;
            for a in g { v.push(Cell { x, y: y + LABEL, w: a * hh, h: hh }); x += a * hh + gap }
            y += hh + LABEL + gap;
        }
        best = (hh, v);
    }
    best.1
}

impl App {
    pub fn toggle_over(&mut self) { unsafe {
        if self.over.is_some() { self.close_over(true); return }
        self.close_center();
        self.close_search(false);
        self.close_spaces();
        let prev = GetForegroundWindow();
        self.scan();
        let s = self.g.scale;
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let Ok(glass) = Glass::new(&self.comp, w!("BrumaVidrio"), true) else { return };
        glass.flat();
        glass.tint(self.accent);
        // Una ventana sin fondo propio: detrás de las miniaturas se ve el vidrio.
        let Ok(host) = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, w!("BrumaVidrio"), w!("Miniaturas de Bruma"), WS_POPUP, 0, 0, sw, sh, None, None, None, None) else { return };
        let Ok(hwnd) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("BrumaPanel"), w!("Ventanas de Bruma"), WS_POPUP, 0, 0, 10, 10, None, None, None, None) else { let _ = DestroyWindow(host); return };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, OVER);
        let mut wins = vec![];
        for h in shell::top_windows() {
            // Un "notch" no es una ventana a la que se quiera ir.
            #[cfg(feature = "demo")]
            if demo::sample(h) == 0 { continue }
            if !shell::is_app_window(h) || self.cfg.above.contains(&shell::title(h)) { continue }
            let small = IsIconic(h).as_bool();
            let mut r = RECT::default();
            if small || DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, std::mem::size_of::<RECT>() as u32).is_err() { r = RECT { left: 0, top: 0, right: 1600, bottom: 1000 } }
            let (w, hh) = ((r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32);
            if w < 60.0 || hh < 40.0 { continue }
            #[cfg(not(feature = "demo"))]
            let id = h.0 as isize;
            #[cfg(not(feature = "demo"))]
            let app = self.dock.as_ref().and_then(|d| d.items.iter().find(|i| i.wins.contains(&id)));
            #[cfg(feature = "demo")]
            let app = self.dock.as_ref().and_then(|d| d.items.get(demo::sample(h) - 1));
            let thumb = if small { 0 } else { DwmRegisterThumbnail(host, h).unwrap_or(0) };
            wins.push(Win { h, title: shell::title(h), thumb, from: Cell { x: r.left as f32 / s, y: r.top as f32 / s, w: w / s, h: hh / s }, to: Cell { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }, small, icon: app.and_then(|a| a.icon.clone()), name: app.map(|a| a.name.clone()).unwrap_or_default() });
        }
        self.over = Some(Over { hwnd, host, glass, wins, sel: 0, t: 0.0, cross: false, prev });
        self.lay_over();
        let o = self.over.as_mut().unwrap();
        o.sel = if o.wins.len() > 1 && o.wins[0].h == prev { 1 } else { 0 };
        let m = MARGIN as f32;
        o.glass.panel(m, m, sw as f32, sh as f32, 0.0);
        o.glass.opacity(0.0);
        let _ = SetWindowPos(o.glass.hwnd, Some(HWND_TOPMOST), -MARGIN, -MARGIN, sw + 2 * MARGIN, sh + 2 * MARGIN, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = SetWindowPos(host, Some(HWND_TOPMOST), 0, 0, sw, sh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        self.over_frame();
        self.paint_over();
        activate_window(self.over.as_ref().unwrap().hwnd);
        SetTimer(Some(self.ctrl), 8, 15, None);
    } }
    fn lay_over(&mut self) { unsafe {
        let s = self.g.scale;
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN) as f32 / s, GetSystemMetrics(SM_CYSCREEN) as f32 / s);
        let Some(o) = &mut self.over else { return };
        let shapes: Vec<f32> = o.wins.iter().map(|w| (w.from.w / w.from.h).clamp(0.4, 3.2)).collect();
        for (w, c) in o.wins.iter_mut().zip(arrange(&shapes, w - 140.0, h - TOP - 60.0)) { w.to = Cell { x: c.x + 70.0, y: c.y + TOP, ..c } }
    } }
    /// Un cuadro de la entrada: cada miniatura viaja desde el lugar real de su ventana.
    pub fn over_frame(&mut self) { unsafe {
        let s = self.g.scale;
        let Some(o) = &mut self.over else { let _ = KillTimer(Some(self.ctrl), 8); return };
        o.t = (o.t + 0.085).min(1.0);
        let e = 1.0 - (1.0 - o.t).powi(3);
        o.glass.opacity(e);
        for w in o.wins.iter().filter(|w| w.thumb != 0) {
            let q = |a: f32, b: f32| ((a + (b - a) * e) * s).round() as i32;
            let (x, y) = (q(w.from.x, w.to.x), q(w.from.y, w.to.y));
            let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY, rcDestination: RECT { left: x, top: y, right: x + q(w.from.w, w.to.w), bottom: y + q(w.from.h, w.to.h) }, opacity: 255, fVisible: BOOL(1), ..Default::default() };
            let _ = DwmUpdateThumbnailProperties(w.thumb, &p);
        }
        if o.t >= 1.0 { let _ = KillTimer(Some(self.ctrl), 8); self.paint_over() }
    } }
    pub fn paint_over(&mut self) {
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let (s, ac) = (self.g.scale, self.accent);
        let Some(o) = &self.over else { return };
        let g = &mut self.g;
        if !g.begin(w, h) { return }
        let (fw, fh) = (w as f32 / s, h as f32 / s);
        g.fill(rc(0.0, 0.0, fw, fh), 0.0, WHITE, 0.012);
        if o.t >= 1.0 {
            g.text(if o.wins.is_empty() { "No hay ventanas abiertas" } else { "Ventanas abiertas" }, rc(0.0, 34.0, fw, 40.0), 24.0, 600, Al::C, WHITE, 0.96);
            for (k, v) in o.wins.iter().enumerate() {
                let (c, on) = (v.to, k == o.sel);
                if v.small {
                    g.fill(rc(c.x, c.y, c.w, c.h), 10.0, WHITE, 0.10);
                    if let Some(i) = &v.icon { g.image(i, c.x + c.w / 2.0 - 30.0, c.y + c.h / 2.0 - 42.0, 60.0, 0.95) }
                    g.text("Minimizada", rc(c.x, c.y + c.h / 2.0 + 24.0, c.w, 22.0), 12.5, 400, Al::C, WHITE, 0.75);
                }
                if on { g.frame(rc(c.x - 4.0, c.y - 4.0, c.w + 8.0, c.h + 8.0), 10.0, 3.0, ac, 1.0) }
                let mut x = c.x;
                if let Some(i) = &v.icon { g.image(i, x, c.y - 27.0, 19.0, 1.0); x += 26.0 }
                g.text(if v.title.is_empty() { &v.name } else { &v.title }, rc(x, c.y - 30.0, c.w - (x - c.x) - if on { 30.0 } else { 0.0 }, 25.0), 13.0, if on { 600 } else { 400 }, Al::L, WHITE, if on { 1.0 } else { 0.85 });
                if on { let r = rc(c.x + c.w - 26.0, c.y - 31.0, 26.0, 24.0); if o.cross { g.fill(r, 7.0, WHITE, 0.2) } g.text("\u{E8BB}", r, 10.0, ICONS, Al::C, WHITE, 0.95) }
            }
        }
        g.end(o.hwnd, 0, 0, 1.0);
    }
    pub fn close_over(&mut self, back: bool) { unsafe {
        let Some(o) = self.over.take() else { return };
        let _ = KillTimer(Some(self.ctrl), 8);
        if back && !DEMO { let _ = SetForegroundWindow(o.prev); }
        for w in &o.wins { if w.thumb != 0 { let _ = DwmUnregisterThumbnail(w.thumb); } }
        let _ = DestroyWindow(o.hwnd);
        let _ = DestroyWindow(o.host);
        drop(o);
        self.g.trim();
        let _ = PostMessageW(Some(self.ctrl), M_TICK, WPARAM(0), LPARAM(0));
    } }
    fn over_go(&mut self, k: usize) { unsafe {
        let Some(h) = self.over.as_ref().and_then(|o| o.wins.get(k)).map(|w| w.h) else { return };
        if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
        let _ = SetForegroundWindow(h);
        self.close_over(false);
    } }
    /// Pide a la ventana que se cierre; ella puede preguntar si quieres guardar.
    fn over_end(&mut self, k: usize) { unsafe {
        let Some(o) = &mut self.over else { return };
        if k >= o.wins.len() { return }
        let w = o.wins.remove(k);
        if w.thumb != 0 { let _ = DwmUnregisterThumbnail(w.thumb); }
        let _ = PostMessageW(Some(w.h), WM_CLOSE, WPARAM(0), LPARAM(0));
        o.sel = o.sel.min(o.wins.len().saturating_sub(1));
        // Las demás se acomodan desde donde están.
        for w in &mut o.wins { let (a, b) = (w.from, w.to); w.from = Cell { w: b.w, h: b.h, ..b }; if a.h > 0.0 { let k = a.w / a.h; w.from.h = w.from.w / k } }
        o.t = 0.4;
        self.lay_over();
        self.paint_over();
        SetTimer(Some(self.ctrl), 8, 15, None);
    } }
}
pub unsafe fn over_proc(a: &mut App, h: HWND, m: u32, w: WPARAM, l: LPARAM, x: f32, y: f32) -> LRESULT {
    let ctrl = a.ctrl;
    let Some(o) = &mut a.over else { return DefWindowProcW(h, m, w, l) };
    if o.hwnd != h { return DefWindowProcW(h, m, w, l) }
    let n = o.wins.len();
    let at = |o: &Over| o.wins.iter().position(|v| { let c = v.to; x >= c.x && x < c.x + c.w && y >= c.y - LABEL && y < c.y + c.h });
    let cross = |o: &Over, k: usize| { let c = o.wins[k].to; x >= c.x + c.w - 28.0 && y < c.y - 5.0 };
    match m {
        WM_ACTIVATE => if w.0 & 0xffff == 0 { let _ = PostMessageW(Some(ctrl), M_CLOSE, WPARAM(h.0 as usize), LPARAM(0)); },
        WM_KEYDOWN => match VIRTUAL_KEY(w.0 as u16) {
            VK_ESCAPE => a.close_over(true),
            VK_RETURN | VK_SPACE => { let k = o.sel; a.over_go(k) }
            VK_RIGHT | VK_TAB if n > 0 => { o.sel = (o.sel + 1) % n; a.paint_over() }
            VK_LEFT if n > 0 => { o.sel = (o.sel + n - 1) % n; a.paint_over() }
            k @ (VK_DOWN | VK_UP) if n > 0 => {
                // A la ventana más cercana de la fila de arriba o abajo.
                let c = o.wins[o.sel].to;
                let dir = if k == VK_DOWN { 1.0 } else { -1.0 };
                let far = |v: &Win| (v.to.x + v.to.w / 2.0 - c.x - c.w / 2.0).abs() + (v.to.y - c.y).abs() * 3.0;
                if let Some((i, _)) = o.wins.iter().enumerate().filter(|(_, v)| (v.to.y - c.y) * dir > 10.0).min_by(|a, b| far(a.1).total_cmp(&far(b.1))) { o.sel = i; a.paint_over() }
            }
            VK_DELETE if n > 0 => { let k = o.sel; a.over_end(k) }
            _ => {}
        },
        WM_MOUSEMOVE => if let Some(k) = at(o) { let c = cross(o, k); if o.sel != k || o.cross != c { o.sel = k; o.cross = c; a.paint_over() } },
        WM_LBUTTONUP => match at(o) { Some(k) if cross(o, k) => a.over_end(k), Some(k) => a.over_go(k), None => a.close_over(true) },
        WM_MBUTTONUP => if let Some(k) = at(o) { a.over_end(k) },
        WM_RBUTTONUP => a.close_over(true),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ninguna_se_pisa_ni_se_sale() {
        for n in 1..=24usize {
            let v: Vec<f32> = (0..n).map(|i| [1.78, 0.6, 1.3, 2.4][i % 4]).collect();
            let c = arrange(&v, 1780.0, 900.0);
            assert_eq!(c.len(), n);
            for (i, a) in c.iter().enumerate() {
                assert!(a.x >= -0.5 && a.x + a.w <= 1780.5 && a.y - LABEL >= -0.5 && a.y + a.h <= 900.5 && a.h > 30.0, "{n} {a:?}");
                for b in &c[i + 1..] { assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y - LABEL || b.y + b.h <= a.y - LABEL) }
            }
        }
        assert!(arrange(&[], 100.0, 100.0).is_empty());
    }
}
