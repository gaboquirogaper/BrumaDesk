//! Espacios de trabajo: cada uno recuerda sus cajas, sus apps del dock, sus widgets y su tema. Cambiar de espacio no toca archivos ni cierra ventanas.
use super::*;

pub const SPACES: isize = -9;
pub const MAX: usize = 9;
const W: f32 = 340.0;
const HEAD_H: f32 = 48.0;
#[derive(Clone, PartialEq, Debug)]
enum Row { Space(usize), New, Name, Title(&'static str), Folder(isize, String), Pin(String, String), AddFolder, AddApp, Hint(&'static str) }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part { Main, Edit, Drop }
pub struct Panel2 { pub hwnd: HWND, glass: Glass, edit: bool, text: String, fresh: bool, hover: Option<(usize, Part)>, back: bool, scroll: f32, sure: Option<usize> }

impl Panel2 { pub fn tint(&self, c: Rgb) { self.glass.tint(c) } }
fn tall(r: &Row) -> f32 { match r { Row::Space(_) => 52.0, Row::New | Row::AddFolder | Row::AddApp => 42.0, Row::Name => 50.0, Row::Title(_) => 32.0, Row::Hint(_) => 28.0, _ => 34.0 } }
/// Nombre libre para un espacio nuevo.
fn fresh_name(v: &[Space]) -> String { (v.len() + 1..).map(|n| format!("Espacio {n}")).find(|n| v.iter().all(|s| s.name != *n)).unwrap_or_default() }

impl App {
    /// Guarda en su sitio lo que se ve ahora.
    pub fn stash(&mut self) {
        if self.cfg.spaces.is_empty() { self.cfg.spaces.push(Space { name: "Personal".into(), ..Default::default() }) }
        self.cfg.space = self.cfg.space.min(self.cfg.spaces.len() - 1);
        let c = &self.cfg;
        let s = Space { name: c.spaces[c.space].name.clone(), theme: c.theme.clone(), pins: c.pins.clone(), boxes: c.boxes.clone(), widgets: c.widgets.clone() };
        self.cfg.spaces[self.cfg.space] = s;
    }
    pub fn space_name(&self) -> String { self.cfg.spaces.get(self.cfg.space).map_or("Personal".into(), |s| s.name.clone()) }
    pub fn go_space(&mut self, k: usize) {
        if k == self.cfg.space || k >= self.cfg.spaces.len() { return }
        self.save(); // deja lo actual en su espacio
        self.load_space(k);
    }
    fn load_space(&mut self, k: usize) { unsafe {
        let s = self.cfg.spaces[k].clone();
        self.cfg.space = k;
        (self.cfg.theme, self.cfg.pins, self.cfg.boxes, self.cfg.widgets) = (s.theme, s.pins, s.boxes, s.widgets);
        self.unpick();
        while !self.panels.is_empty() { self.remove_panel(0) }
        self.skin();
        for w in self.cfg.widgets.clone() { if w.on { self.add_widget(&w) } }
        for b in self.cfg.boxes.clone() { self.add_box(&b) }
        // Elevados (Win+D): todos los contenidos por delante de todos los vidrios. Si no, vidrios al fondo.
        if self.raised {
            let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            for p in &self.panels { let _ = SetWindowPos(p.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, f); }
            for h in self.spaces.iter().flat_map(|p| [p.glass.hwnd, p.hwnd]) { let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, f); }
            if let Some(s) = &self.settings { s.front() }
        } else { self.sink() }
        self.pins_to_dock();
        self.redeal();
        self.repaint();
        self.save();
        let _ = PostMessageW(Some(self.ctrl), M_TICK, WPARAM(0), LPARAM(0));
    } }
    /// Reemplaza lo anclado en el dock y conserva los iconos que ya estaban cargados.
    fn pins_to_dock(&mut self) {
        let Some(d) = &mut self.dock else { return };
        (d.down, d.hover) = (None, None);
        let old = std::mem::take(&mut d.items);
        let (mut keep, rest): (Vec<App1>, Vec<App1>) = old.into_iter().partition(|i| i.path != TRASH && !i.sep && !i.path.starts_with("bruma:"));
        let mut items: Vec<App1> = vec![];
        let mut tail = vec![];
        for i in rest { if i.path.starts_with("bruma:") { items.push(i) } else { tail.push(i) } }
        for p in self.cfg.pins.clone() {
            let mut e = match keep.iter().position(|i| i.path == p) { Some(k) => keep.remove(k), None => self.entry(&p, true) };
            (e.pinned, e.wins) = (true, vec![]);
            items.push(e);
        }
        items.extend(tail); // separador y papelera
        if let Some(d) = &mut self.dock { d.items = items }
        self.scan(); // las apps abiertas de otros espacios siguen a la vista
        self.size_dock();
    }
    pub fn new_space(&mut self) {
        self.save();
        if self.cfg.spaces.len() >= MAX { return }
        let mut s = self.cfg.spaces[self.cfg.space].clone();
        s.name = fresh_name(&self.cfg.spaces);
        s.boxes.clear();
        self.cfg.spaces.push(s);
        self.load_space(self.cfg.spaces.len() - 1);
        self.edit_space(true);
    }
    fn drop_space(&mut self, k: usize) {
        if self.cfg.spaces.len() < 2 || k >= self.cfg.spaces.len() { return }
        self.save();
        let here = k == self.cfg.space;
        self.cfg.spaces.remove(k);
        if k < self.cfg.space { self.cfg.space -= 1 }
        if here { self.load_space(k.min(self.cfg.spaces.len() - 1)) } else { self.save() }
        self.paint_bar();
    }
    /// Abre los detalles del espacio actual.
    pub fn edit_space(&mut self, fresh: bool) {
        if self.spaces.is_none() { self.toggle_spaces() }
        let n = self.space_name();
        if let Some(p) = &mut self.spaces { (p.edit, p.text, p.fresh, p.scroll, p.hover, p.sure) = (true, n, fresh, 0.0, None, None) }
        self.paint_spaces();
    }
    fn rename(&mut self) {
        let Some(p) = &mut self.spaces else { return };
        if !p.edit { return }
        let t = p.text.trim().to_string();
        if t.is_empty() { return }
        if let Some(s) = self.cfg.spaces.get_mut(self.cfg.space) { if s.name != t { s.name = t; self.save(); self.paint_bar() } }
    }
    pub fn toggle_spaces(&mut self) { unsafe {
        if self.spaces.is_some() { self.close_spaces(); return }
        self.stash();
        let Ok(glass) = Glass::new(&self.comp, w!("BrumaVidrio"), true) else { return };
        glass.tint(self.accent);
        let Ok(hwnd) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("BrumaPanel"), w!("Espacios de Bruma"), WS_POPUP, 0, 0, 10, 10, None, None, None, None) else { return };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, SPACES);
        self.spaces = Some(Panel2 { hwnd, glass, edit: false, text: String::new(), fresh: false, hover: None, back: false, scroll: 0.0, sure: None });
        self.paint_spaces();
        let p = self.spaces.as_ref().unwrap();
        let _ = ShowWindow(p.glass.hwnd, SW_SHOWNOACTIVATE);
        activate_window(hwnd);
    } }
    pub fn close_spaces(&mut self) {
        self.rename();
        if let Some(p) = self.spaces.take() { unsafe { let _ = DestroyWindow(p.hwnd); } drop(p); self.g.trim() }
    }
    fn space_rows(&self) -> Vec<Row> {
        let Some(p) = &self.spaces else { return vec![] };
        if !p.edit {
            let mut v: Vec<Row> = (0..self.cfg.spaces.len()).map(Row::Space).collect();
            if v.len() < MAX { v.push(Row::New) }
            return v
        }
        let mut v = vec![Row::Name, Row::Title("Carpetas en el escritorio")];
        for q in &self.panels { if let Kind::Box(b) = &q.kind { v.push(Row::Folder(q.id, b.title.clone())) } }
        v.push(Row::AddFolder);
        v.push(Row::Title("Apps en el dock"));
        if let Some(d) = &self.dock { for i in d.items.iter().filter(|i| i.pinned) { v.push(Row::Pin(i.path.clone(), i.name.clone())) } }
        v.push(Row::AddApp);
        v.push(Row::Hint("Quitar algo de aquí no borra nada de tu PC."));
        v
    }
    /// Altura visible de la lista y altura total.
    fn space_size(&self) -> (f32, f32) {
        let all: f32 = self.space_rows().iter().map(tall).sum::<f32>() + 10.0;
        let max = unsafe { GetSystemMetrics(SM_CYSCREEN) } as f32 / self.g.scale - bar::H * self.cfg.bar_k - HEAD_H - 90.0;
        (all.min(max), all)
    }
    fn space_at(&self, x: f32, y: f32) -> Option<(usize, Part)> {
        let p = self.spaces.as_ref()?;
        if y < HEAD_H || !(8.0..W - 8.0).contains(&x) { return None }
        let mut t = HEAD_H - p.scroll;
        for (k, r) in self.space_rows().iter().enumerate() {
            let h = tall(r);
            if y >= t && y < t + h {
                let part = match r { Row::Space(_) if x >= W - 48.0 => Part::Drop, Row::Space(_) if x >= W - 84.0 => Part::Edit, Row::Folder(..) | Row::Pin(..) if x >= W - 48.0 => Part::Drop, _ => Part::Main };
                return if matches!(r, Row::Title(_) | Row::Hint(_)) { None } else { Some((k, part)) };
            }
            t += h;
        }
        None
    }
    pub fn paint_spaces(&mut self) {
        let rows = self.space_rows();
        let (vis, all) = self.space_size();
        let (s, ac) = (self.g.scale, self.accent);
        let Some(p) = &mut self.spaces else { return };
        p.scroll = p.scroll.clamp(0.0, (all - vis).max(0.0));
        let h = HEAD_H + vis;
        let (pw, ph) = ((W * s) as i32, (h * s) as i32);
        let (x, y) = (unsafe { GetSystemMetrics(SM_CXSCREEN) } - pw - (12.0 * s) as i32, ((bar::H * self.cfg.bar_k + 10.0) * s) as i32);
        let g = &mut self.g;
        if !g.begin(pw, ph) { return }
        let rad = g.rad;
        let frame = rc(0.0, 0.0, W, h);
        g.fill(frame, rad, VEIL, 0.42);
        g.rim(frame, rad);
        if p.edit {
            if p.back { g.fill(rc(10.0, 9.0, 32.0, 32.0), 9.0, WHITE, 0.15) }
            g.text("\u{E76B}", rc(10.0, 9.0, 32.0, 32.0), 12.0, ICONS, Al::C, WHITE, 0.95);
            g.text("Personalizar espacio", rc(48.0, 8.0, 260.0, 34.0), 15.0, 600, Al::L, WHITE, 0.97);
        } else { g.text("Espacios de trabajo", rc(20.0, 8.0, 280.0, 34.0), 15.0, 600, Al::L, WHITE, 0.97) }
        g.clip(rc(1.0, HEAD_H, W - 2.0, vis - 4.0));
        let mut t = HEAD_H - p.scroll;
        for (k, r) in rows.iter().enumerate() {
            let hh = tall(r);
            let over = p.hover.filter(|q| q.0 == k).map(|q| q.1);
            let area = rc(10.0, t + 1.0, W - 20.0, hh - 3.0);
            let small = |g: &mut Gfx, x: f32, icon: &str, on: bool| { let b = rc(x, t + hh / 2.0 - 15.0, 30.0, 29.0); if on { g.fill(b, 8.0, WHITE, 0.2) } g.text(icon, b, 12.5, ICONS, Al::C, WHITE, if on { 1.0 } else { 0.7 }) };
            match r {
                Row::Space(i) => {
                    let (q, here) = (&self.cfg.spaces[*i], *i == self.cfg.space);
                    if here || over.is_some() { g.fill(area, 11.0, WHITE, if here { 0.15 } else { 0.08 }) }
                    if here { g.fill(rc(14.0, t + 15.0, 3.0, 20.0), 1.5, ac, 1.0) }
                    if p.sure == Some(*i) {
                        g.text("¿Quitar este espacio?", rc(26.0, t + 4.0, 230.0, 24.0), 13.5, 600, Al::L, WHITE, 0.97);
                        g.text("Tus archivos no se borran. Toca ✓ para quitar.", rc(26.0, t + 24.0, 240.0, 20.0), 11.0, 400, Al::L, WHITE, 0.75);
                        small(g, W - 48.0, "\u{E73E}", true);
                    } else {
                        g.text(&q.name, rc(26.0, t + 4.0, 220.0, 24.0), 13.5, 600, Al::L, WHITE, 0.97);
                        let n = |n: usize, a: &str| format!("{n} {a}{}", if n == 1 { "" } else { "s" });
                        g.text(&format!("{} · {}", n(q.boxes.len(), "carpeta"), n(q.pins.len(), "app")), rc(26.0, t + 24.0, 220.0, 20.0), 11.5, 400, Al::L, WHITE, 0.7);
                        small(g, W - 82.0, "\u{E70F}", over == Some(Part::Edit));
                        if self.cfg.spaces.len() > 1 { small(g, W - 48.0, "\u{E74D}", over == Some(Part::Drop)) }
                    }
                }
                Row::New | Row::AddFolder | Row::AddApp => {
                    if over.is_some() { g.fill(area, 11.0, WHITE, 0.12) }
                    g.text("\u{E710}", rc(18.0, t, 26.0, hh), 12.5, ICONS, Al::C, ac, 1.0);
                    g.text(match r { Row::New => "Agregar espacio", Row::AddFolder => "Agregar carpeta…", _ => "Agregar app…" }, rc(50.0, t, 240.0, hh), 13.0, 600, Al::L, WHITE, 0.95);
                }
                Row::Name => {
                    let b = rc(16.0, t + 3.0, W - 32.0, 38.0);
                    g.fill(b, 10.0, WHITE, 0.11);
                    g.frame(b, 10.0, 1.4, ac, 0.9);
                    let tw = g.measure(&p.text, 14.5, 600).min(W - 64.0);
                    if p.fresh { g.fill(rc(27.0, t + 11.0, tw + 3.0, 22.0), 3.0, ac, 0.4) }
                    g.text(&p.text, rc(28.0, t + 3.0, W - 58.0, 38.0), 14.5, 600, Al::L, WHITE, 0.98);
                    g.line(30.0 + tw, t + 13.0, 30.0 + tw, t + 31.0, 1.8, ac, 1.0);
                }
                Row::Title(n) => g.text(n, rc(20.0, t + 6.0, 280.0, 24.0), 12.0, 600, Al::L, WHITE, 0.7),
                Row::Hint(n) => g.text(n, rc(20.0, t, 300.0, hh), 11.5, 400, Al::L, WHITE, 0.65),
                Row::Folder(_, n) | Row::Pin(_, n) => {
                    if over.is_some() { g.fill(area, 9.0, WHITE, 0.08) }
                    g.text(if matches!(r, Row::Folder(..)) { "\u{E8B7}" } else { "\u{E737}" }, rc(18.0, t, 26.0, hh), 13.0, ICONS, Al::C, WHITE, 0.75);
                    g.text(n, rc(50.0, t, 220.0, hh), 13.0, 400, Al::L, WHITE, 0.95);
                    small(g, W - 48.0, "\u{E8BB}", over == Some(Part::Drop));
                }
            }
            t += hh;
        }
        g.unclip();
        if all > vis { let th = (vis * vis / all).max(26.0); g.fill(rc(W - 6.0, HEAD_H + (vis - th - 6.0) * p.scroll / (all - vis), 3.0, th), 1.5, WHITE, 0.4) }
        g.end(p.hwnd, x, y, 1.0);
        let m = MARGIN as f32;
        p.glass.panel(m, m, pw as f32, ph as f32, rad * s);
        unsafe { let _ = SetWindowPos(p.glass.hwnd, None, x - MARGIN, y - MARGIN, pw + 2 * MARGIN, ph + 2 * MARGIN, SWP_NOZORDER | SWP_NOACTIVATE); }
    }
    fn space_click(&mut self, k: usize, part: Part) {
        let rows = self.space_rows();
        let Some(r) = rows.get(k).cloned() else { return };
        let sure = self.spaces.as_mut().and_then(|p| p.sure.take());
        match (r, part) {
            (Row::Space(i), Part::Drop) if self.cfg.spaces.len() > 1 => if sure == Some(i) { self.drop_space(i) } else if let Some(p) = &mut self.spaces { p.sure = Some(i) },
            (Row::Space(i), Part::Edit) => { self.go_space(i); self.edit_space(false); return }
            (Row::Space(i), _) if sure != Some(i) => { self.go_space(i); if !DEMO { self.close_spaces(); return } }
            (Row::New, _) => { self.new_space(); return }
            (Row::AddFolder | Row::AddApp, _) => {
                self.rename();
                // El selector toma el foco y esta ventana se cierra; vuelve sola cuando llega lo elegido.
                self.editing = true;
                if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).arg(if rows[k] == Row::AddFolder { "--elegir-carpeta" } else { "--elegir-app" }).spawn(); }
            }
            (Row::Folder(id, _), Part::Drop) => if let Some(i) = self.index(id) { self.remove_panel(i); self.redeal(); self.save() },
            (Row::Pin(path, _), Part::Drop) => {
                if let Some(d) = &mut self.dock { if let Some(i) = d.items.iter_mut().find(|i| i.pinned && i.path == path) { i.pinned = false } }
                self.scan();
                self.size_dock(); self.paint_dock(); self.save();
            }
            _ => {}
        }
        self.paint_spaces();
    }
}
pub unsafe fn spaces_proc(a: &mut App, h: HWND, m: u32, w: WPARAM, l: LPARAM, x: f32, y: f32) -> LRESULT {
    let ctrl = a.ctrl;
    let at = a.space_at(x, y);
    let Some(p) = &mut a.spaces else { return DefWindowProcW(h, m, w, l) };
    if p.hwnd != h { return DefWindowProcW(h, m, w, l) }
    let back = p.edit && x < 46.0 && y < HEAD_H;
    match m {
        WM_ACTIVATE => if w.0 & 0xffff == 0 { let _ = PostMessageW(Some(ctrl), M_CLOSE, WPARAM(h.0 as usize), LPARAM(0)); },
        WM_KEYDOWN => match VIRTUAL_KEY(w.0 as u16) {
            VK_ESCAPE => a.close_spaces(),
            VK_RETURN if p.edit => { p.fresh = false; a.rename(); a.paint_spaces() }
            _ => {}
        },
        WM_CHAR if p.edit => {
            let c = char::from_u32(w.0 as u32).unwrap_or('\0');
            if c == '\u{8}' { if p.fresh { p.text.clear() } else { p.text.pop(); } } else if !c.is_control() && c != '|' { if p.fresh { p.text.clear() } if p.text.chars().count() < 24 { p.text.push(c) } } else { return LRESULT(0) }
            p.fresh = false;
            a.paint_spaces();
        }
        WM_MOUSEMOVE => if p.hover != at || p.back != back { p.hover = at; p.back = back; a.paint_spaces() },
        WM_MOUSELEAVE => { p.hover = None; p.back = false; a.paint_spaces() }
        WM_LBUTTONUP => if back { a.rename(); if let Some(p) = &mut a.spaces { p.edit = false; p.scroll = 0.0 } a.paint_spaces() } else if let Some((k, q)) = at { a.space_click(k, q) } else { p.sure = None; a.paint_spaces() },
        WM_MOUSEWHEEL => { p.scroll -= ((w.0 >> 16) as i16) as f32 / 120.0 * 60.0; p.hover = None; a.paint_spaces() }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nombres_sin_repetir() {
        let s = |n: &str| Space { name: n.into(), ..Default::default() };
        assert_eq!(fresh_name(&[s("Personal")]), "Espacio 2");
        assert_eq!(fresh_name(&[s("Personal"), s("Espacio 3")]), "Espacio 4");
    }
}
