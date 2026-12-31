//! Barra superior, centro de control y reemplazo (reversible) de la barra de tareas.
use super::*;
use crate::status::Cmd;

pub const BAR: isize = -7;
pub const CENTER: isize = -6;
pub const START: &str = "bruma:inicio";
/// Botón del dock que abre la vista de ventanas.
pub const WINS: &str = "bruma:ventanas";
pub const H: f32 = 30.0;
const CW: f32 = 330.0;
const CH: f32 = 451.0;
const RED: Rgb = [1.0, 0.45, 0.42];
const DARK_RED: Rgb = [0.78, 0.13, 0.14];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hot { Menu, Play, Song, Tray, Mic, Vol, Net, Battery, Find, Spaces, Panel, Clock }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part { Out(usize), Prev, Play, Next, Mute, Vol, MicMute, Mic, Net, Blue, Quick, Settings, Own }
pub struct Bar { pub hwnd: HWND, pub glass: Glass, spots: Vec<(Hot, f32, f32)>, hover: Option<Hot>, pub name: String, pub shown: bool }
pub struct Center { pub hwnd: HWND, glass: Glass, hover: Option<Part>, drag: Option<Part> }

pub fn press(keys: &[VIRTUAL_KEY]) { unsafe {
    let k = |v: VIRTUAL_KEY, up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: v, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
    let v: Vec<INPUT> = keys.iter().map(|&x| k(x, false)).chain(keys.iter().rev().map(|&x| k(x, true))).collect();
    SendInput(&v, std::mem::size_of::<INPUT>() as i32);
} }
pub fn tray_wnd() -> Option<HWND> { unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok() } }
fn appbar(h: HWND) -> APPBARDATA { APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: h, ..Default::default() } }
pub fn taskbar_state() -> u8 { unsafe { SHAppBarMessage(ABM_GETSTATE, &mut appbar(HWND::default())) as u8 } }
pub fn set_taskbar(state: u8, visible: bool) { unsafe {
    if DEMO { return }
    let Some(t) = tray_wnd() else { return };
    let mut d = appbar(t);
    d.lParam = LPARAM(state as isize);
    SHAppBarMessage(ABM_SETSTATE, &mut d);
    let _ = ShowWindow(t, if visible { SW_SHOWNA } else { SW_HIDE });
} }
/// Oculta los iconos del escritorio (solo la vista: no toca archivos) o los devuelve si fue Bruma quien los ocultó.
pub fn desktop_icons(hide: bool) { unsafe {
    let view = |h: HWND| FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None).ok();
    let v = FindWindowW(w!("Progman"), None).ok().and_then(view).or_else(|| shell::top_windows().into_iter().filter(|&h| shell::is_desktop(h)).find_map(view));
    let Some(list) = v.and_then(|v| FindWindowExW(Some(v), None, w!("SysListView32"), None).ok()) else { return };
    let tag = w!("BrumaOculto");
    if hide {
        if IsWindowVisible(list).as_bool() && SetPropW(list, tag, Some(HANDLE(1 as _))).is_ok() { let _ = ShowWindow(list, SW_HIDE); }
    } else if !GetPropW(list, tag).is_invalid() {
        let _ = RemovePropW(list, tag);
        let _ = ShowWindow(list, SW_SHOWNA);
    }
} }
/// Proceso vigilante: si Bruma termina por cualquier motivo, devuelve la barra de tareas y los iconos del escritorio.
pub fn guard(pid: u32) { unsafe {
    if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) { WaitForSingleObject(p, INFINITE); }
    std::thread::sleep(std::time::Duration::from_millis(1500));
    if FindWindowW(w!("BrumaControl"), None).is_ok() { return }
    desktop_icons(false);
    shell::restore_folders();
    let state = std::fs::read_to_string(config::file()).map_or(255, |t| Config::parse(&t).taskbar);
    if state == 255 { return } // la barra de Windows no estaba reemplazada
    // Tras una caída, Windows puede ignorar el primer aviso: se insiste hasta confirmar el estado original.
    for _ in 0..10 {
        if FindWindowW(w!("BrumaControl"), None).is_ok() { return }
        set_taskbar(state, true);
        std::thread::sleep(std::time::Duration::from_millis(500));
        if taskbar_state() == state && tray_wnd().is_some_and(|t| IsWindowVisible(t).as_bool()) { return }
    }
} }

impl App {
    pub fn start_guard(&mut self) {
        if let Ok(e) = std::env::current_exe() { self.guard = std::process::Command::new(e).args(["--guardia", &std::process::id().to_string()]).spawn().ok(); }
    }
    pub fn stop_guard(&mut self) { if let Some(mut g) = self.guard.take() { let _ = g.kill(); let _ = g.wait(); } }
    /// Si una caja ya muestra el escritorio, sus iconos no se repiten en el fondo.
    pub fn sync_icons(&self) {
        desktop_icons(self.veil_desktop());
    }
    /// Apps tipo "notch" (lista `encima`): quedan pegadas al borde de la pantalla y por delante de la barra.
    pub fn lift(&self) { unsafe {
        let Some(b) = self.bar.as_ref().filter(|b| b.shown) else { return };
        for h in shell::top_windows() {
            if !IsWindowVisible(h).as_bool() || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 { continue }
            let t = shell::title(h);
            if !self.cfg.above.iter().any(|a| *a == t) { continue }
            let mut r = RECT::default();
            if GetWindowRect(h, &mut r).is_err() || r.top < 0 || r.top > self.px(H * self.cfg.bar_k) + 2 { continue }
            let (mut n, mut front) = (GetWindow(h, GW_HWNDNEXT), false);
            while let Ok(x) = n { if x == b.hwnd { front = true; break } n = GetWindow(x, GW_HWNDNEXT) }
            if r.top != 0 || !front { let _ = SetWindowPos(h, Some(HWND_TOPMOST), r.left, 0, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS); }
        }
    } }
    /// Oculta la barra de tareas, recordando cómo estaba, y crea la barra superior.
    pub fn bar_on(&mut self) { unsafe {
        if self.cfg.taskbar == 255 { self.cfg.taskbar = taskbar_state(); self.cfg.save() }
        if self.guard.is_none() && !DEMO { return } // sin vigilante no se toca la barra de Windows
        set_taskbar(1, false);
        let Ok(glass) = Glass::new(&self.comp, w!("BrumaVidrio"), true) else { return };
        glass.tint(self.accent);
        let Ok(hwnd) = self.window(BAR, true) else { return };
        self.bar = Some(Bar { hwnd, glass, spots: vec![], hover: None, name: String::new(), shown: true });
        if !DEMO { SHAppBarMessage(ABM_NEW, &mut appbar(hwnd)); }
        self.reserve();
        self.paint_bar();
        let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let b = self.bar.as_ref().unwrap();
        let _ = SetWindowPos(b.glass.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, f);
        let _ = SetWindowPos(b.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, f);
        self.mini_front();
    } }
    /// Aparta la franja superior para que las ventanas maximizadas no queden debajo.
    pub fn reserve(&self) { unsafe {
        if DEMO { return }
        let Some(b) = &self.bar else { return };
        let mut d = appbar(b.hwnd);
        d.uEdge = ABE_TOP;
        d.rc = RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: self.px(H * self.cfg.bar_k) };
        SHAppBarMessage(ABM_QUERYPOS, &mut d);
        d.rc.bottom = d.rc.top + self.px(H * self.cfg.bar_k);
        SHAppBarMessage(ABM_SETPOS, &mut d);
    } }
    pub fn bar_off(&mut self) { unsafe {
        self.close_center();
        if let Some(b) = self.bar.take() { SHAppBarMessage(ABM_REMOVE, &mut appbar(b.hwnd)); let _ = DestroyWindow(b.hwnd); }
        if self.cfg.taskbar != 255 { set_taskbar(self.cfg.taskbar, true); self.cfg.taskbar = 255 }
        self.peek = None;
        self.paint_mini();
    } }
    /// Muestra un momento la barra de Windows, para usar los iconos junto al reloj.
    pub fn peek_taskbar(&mut self) { unsafe {
        if DEMO { return }
        if self.peek.take().is_some() { set_taskbar(1, false); return }
        let Some(t) = tray_wnd() else { return };
        self.peek = Some(std::time::Instant::now());
        self.set_show(false);
        set_taskbar(0, true); // fija: con "ocultar automáticamente" quedaría fuera de la pantalla
        let _ = SetForegroundWindow(t);
    } }
    /// Devuelve true mientras la barra de Windows esté a la vista a pedido del usuario.
    pub fn watch_taskbar(&mut self) -> bool { unsafe {
        if DEMO { return false }
        if self.bar.is_none() { return false }
        let Some(t) = tray_wnd() else { return false };
        if let Some(p) = self.peek {
            let mut c = POINT::default();
            let _ = GetCursorPos(&mut c);
            let cls = shell::class_of(GetForegroundWindow());
            let using = (cls.contains("Tray") && p.elapsed().as_secs() < 10) || cls.contains("Xaml") || cls.contains("Overflow") || cls == "#32768" || c.y > GetSystemMetrics(SM_CYSCREEN) - self.px(60.0);
            if using || p.elapsed().as_secs() < 3 { return true }
            self.peek = None;
        }
        if IsWindowVisible(t).as_bool() { set_taskbar(1, false); }
        false
    } }
    pub fn show_bar(&mut self, on: bool) { unsafe {
        let Some(b) = &mut self.bar else { return };
        if b.shown == on { return }
        b.shown = on;
        for h in [b.glass.hwnd, b.hwnd] { let _ = ShowWindow(h, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }); }
        // Un juego "siempre encima" la dejaría tapada.
        if on { for h in [b.glass.hwnd, b.hwnd] { let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } }
        self.paint_mini();
    } }
    /// Nombre de la app activa, para la izquierda de la barra.
    pub fn active_name(&mut self) {
        let fg = self.fg;
        let n = self.dock.as_ref().and_then(|d| d.items.iter().find(|i| i.wins.contains(&fg))).map_or("Escritorio".to_string(), |i| i.name.clone());
        if let Some(b) = &mut self.bar { if b.name != n && !shell::class_of(HWND(fg as _)).starts_with("Bruma") { b.name = n; self.paint_bar() } }
    }
    pub fn paint_bar(&mut self) {
        // Toda la barra se dibuja a escala según el ajuste de tamaño.
        let real = self.g.scale;
        self.g.scale = real * self.cfg.bar_k;
        self.draw_bar();
        self.g.scale = real;
        self.paint_mini();
    }
    fn draw_bar(&mut self) {
        let (s, ac) = (self.g.scale, self.accent);
        let Some(b) = &mut self.bar else { return };
        let pw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let (w, ph) = (pw as f32 / s, (H * s).round() as i32);
        let (g, st) = (&mut self.g, &self.status);
        if !g.begin(pw, ph) { return }
        let red = if g.light() { DARK_RED } else { RED };
        // Con un solo espacio basta el icono; con varios se ve en cuál estás.
        let space = if self.cfg.spaces.len() > 1 { self.cfg.spaces.get(self.cfg.space).map_or("", |s| &s.name) } else { "" };
        g.fill(rc(0.0, 0.0, w, H), 0.0, VEIL, 0.16);
        g.line(0.0, H - 0.5, w, H - 0.5, 1.0, WHITE, 0.10);
        let t = unsafe { GetLocalTime() };
        let day = DAYS[t.wDayOfWeek as usize % 7].chars().take(3).collect::<String>();
        let clock = format!("{day} {} {}   {}:{:02}", t.wDay, &MONTHS[(t.wMonth as usize + 11) % 12][..3], t.wHour, t.wMinute);
        b.spots.clear();
        // Derecha → izquierda
        let mut x = w - 8.0;
        let cw = g.measure(&clock, 12.5, 600) + 46.0;
        let mut spots = vec![(Hot::Clock, cw), (Hot::Panel, 32.0), (Hot::Spaces, if space.is_empty() { 32.0 } else { (g.measure(space, 12.5, 500) + 42.0).min(170.0) }), (Hot::Find, 32.0)];
        if st.battery.is_some() { spots.push((Hot::Battery, 62.0)) }
        spots.push((Hot::Net, 32.0));
        spots.push((Hot::Vol, 32.0));
        if st.mic.is_some() { spots.push((Hot::Mic, 32.0)) }
        spots.push((Hot::Tray, 30.0));
        let song = st.media.as_ref().map(|(t, a, _)| if a.is_empty() { t.clone() } else { format!("{t} · {a}") });
        if let Some(n) = &song { spots.push((Hot::Song, (g.measure(n, 12.5, 400) + 18.0).min(230.0) + wave::MW + 6.0)); spots.push((Hot::Play, 30.0)) }
        self.wave.at = (0.0, 0.0);
        for (h, sw) in spots { x -= sw; b.spots.push((h, x, sw)); if h == Hot::Song { self.wave.at = (x + sw - wave::MW - 6.0, 0.0) } }
        let nw = g.measure(&b.name, 13.0, 600);
        b.spots.push((Hot::Menu, 8.0, 38.0));
        for &(h, x, sw) in &b.spots {
            if b.hover == Some(h) { g.fill(rc(x + 1.0, 3.0, sw - 2.0, H - 6.0), 7.0, WHITE, 0.15) }
            let r = rc(x, 0.0, sw, H - 1.0);
            let mut icon = |c: &str, col: Rgb| g.text(c, r, 14.0, ICONS, Al::C, col, 0.95);
            match h {
                Hot::Menu => for (k, top) in [(0.0, 13.0), (1.0, 8.0), (2.0, 11.0)] { g.fill(rc(x + 11.5 + k * 6.0, top, 3.5, 22.0 - top), 1.7, ac, 1.0) },
                Hot::Clock => { g.text(&clock, rc(x + 10.0, 0.0, sw - 30.0, H - 1.0), 12.5, 600, Al::L, WHITE, 0.96); g.text("\u{EA8F}", rc(x + sw - 26.0, 0.0, 20.0, H - 1.0), 13.0, ICONS, Al::C, WHITE, 0.9) }
                Hot::Panel => icon("\u{E9E9}", WHITE),
                Hot::Spaces => {
                    for (k, c) in [ac, WHITE, WHITE, WHITE].into_iter().enumerate() { g.fill(rc(x + 10.0 + (k % 2) as f32 * 7.0, 8.5 + (k / 2) as f32 * 7.0, 5.5, 5.5), 1.6, c, 0.95) }
                    g.text(space, rc(x + 30.0, 0.0, sw - 34.0, H - 1.0), 12.5, 500, Al::L, WHITE, 0.94);
                }
                Hot::Find => icon("\u{E721}", WHITE),
                Hot::Tray => icon("\u{E70D}", WHITE),
                Hot::Net => match &st.net { Some((true, _)) => icon("\u{E701}", WHITE), Some(_) => icon("\u{E839}", WHITE), None => icon("\u{EB55}", red) },
                Hot::Vol => icon(if st.mute || st.vol == 0 { "\u{E74F}" } else if st.vol < 34 { "\u{E993}" } else if st.vol < 67 { "\u{E994}" } else { "\u{E995}" }, if st.mute { red } else { WHITE }),
                Hot::Mic => { let m = st.mic.is_some_and(|m| m.1); icon(if m { "\u{EC54}" } else { "\u{E720}" }, if m { red } else { WHITE }) }
                Hot::Battery => if let Some((p, ac_on)) = st.battery { g.text(if ac_on { "\u{E83E}" } else { "\u{E83F}" }, rc(x + 4.0, 0.0, 20.0, H - 1.0), 14.0, ICONS, Al::C, WHITE, 0.95); g.text(&format!("{p}%"), rc(x + 24.0, 0.0, 36.0, H - 1.0), 12.0, 400, Al::L, WHITE, 0.9) },
                Hot::Play => icon(if st.media.as_ref().is_some_and(|m| m.2) { "\u{E769}" } else { "\u{E768}" }, ac),
                Hot::Song => g.text(song.as_deref().unwrap_or(""), rc(x + 6.0, 0.0, sw - 18.0 - wave::MW, H - 1.0), 12.5, 400, Al::L, WHITE, 0.88),
            }
        }
        g.text(&b.name, rc(50.0, 0.0, nw + 6.0, H - 1.0), 13.0, 600, Al::L, WHITE, 0.96);
        g.end(b.hwnd, 0, 0, 1.0);
        let m = MARGIN as f32;
        b.glass.panel(m, m, pw as f32, ph as f32, 0.0);
        unsafe { let _ = SetWindowPos(b.glass.hwnd, None, -MARGIN, -MARGIN, pw + 2 * MARGIN, ph + 2 * MARGIN, SWP_NOZORDER | SWP_NOACTIVATE); }
    }
    pub fn status_ready(&mut self) {
        if let Some(s) = status::NOW.lock().unwrap().take() { if self.center.as_ref().is_none_or(|c| c.drag.is_none()) { self.status = s } }
        self.song_changed();
        self.paint_bar();
        self.paint_center();
    }
    pub fn toggle_center(&mut self) { unsafe {
        if self.center.is_some() { self.close_center(); return }
        let Ok(glass) = Glass::new(&self.comp, w!("BrumaVidrio"), true) else { return };
        glass.tint(self.accent);
        let Ok(hwnd) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("BrumaPanel"), w!("Centro de control de Bruma"), WS_POPUP, 0, 0, 10, 10, None, None, None, None) else { return };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, CENTER);
        self.center = Some(Center { hwnd, glass, hover: None, drag: None });
        let _ = self.cmd.send(Cmd::Refresh);
        self.paint_center();
        let c = self.center.as_ref().unwrap();
        let _ = ShowWindow(c.glass.hwnd, SW_SHOWNOACTIVATE);
        activate_window(hwnd);
    } }
    pub fn close_center(&mut self) { if let Some(c) = self.center.take() { unsafe { let _ = DestroyWindow(c.hwnd); } self.g.trim() } }
    pub fn paint_center(&mut self) {
        let (s, ac) = (self.g.scale, self.accent);
        let Some(c) = &self.center else { return };
        let n = self.status.outs.len().min(OUTS);
        let ch = CH + extra(n);
        let (pw, ph) = ((CW * s) as i32, (ch * s) as i32);
        let (x, y) = (unsafe { GetSystemMetrics(SM_CXSCREEN) } - pw - (12.0 * s) as i32, ((H * self.cfg.bar_k + 10.0) * s) as i32);
        let wave = self.wave_color();
        let (g, st) = (&mut self.g, &self.status);
        if !g.begin(pw, ph) { return }
        let (rad, red) = (g.rad, if g.light() { DARK_RED } else { RED });
        let all = rc(0.0, 0.0, CW, ch);
        g.fill(all, rad, VEIL, 0.28);
        g.rim(all, rad);
        let on = |p| if c.hover == Some(p) { 1.0 } else { 0.8 };
        // Música
        g.fill(rc(12.0, 12.0, CW - 24.0, 134.0), 14.0, WHITE, 0.07);
        match &st.media {
            Some((t, a, play)) => {
                let art = rc(24.0, 22.0, 76.0, 76.0);
                match &self.wave.cover { Some(b) => g.cover(b, art, 10.0, true), None => { g.fill(art, 10.0, WHITE, 0.10); g.text("\u{E8D6}", art, 26.0, ICONS, Al::C, WHITE, 0.7) } }
                g.text(t, rc(112.0, 22.0, CW - 136.0, 22.0), 13.5, 600, Al::L, WHITE, 0.97);
                g.text(a, rc(112.0, 42.0, CW - 136.0, 18.0), 12.0, 400, Al::L, WHITE, 0.7);
                self.wave.draw(g, wave, rc(112.0, 66.0, CW - 136.0, 32.0));
                for (p, i) in [(Part::Prev, "\u{E892}"), (Part::Play, if *play { "\u{E769}" } else { "\u{E768}" }), (Part::Next, "\u{E893}")] { g.text(i, spot(p, n), 17.0, ICONS, Al::C, if p == Part::Play { ac } else { WHITE }, on(p)) }
            }
            None => g.text("Nada en reproducción", rc(12.0, 12.0, CW - 24.0, 134.0), 13.0, 400, Al::C, WHITE, 0.55),
        }
        // Deslizadores con trazos, como los widgets
        let (mv, mm) = st.mic.unwrap_or((0, true));
        for (y, name, v, mute, pm, ps, i) in [(158.0, "Sonido", st.vol, st.mute, Part::Mute, Part::Vol, if st.mute { "\u{E74F}" } else { "\u{E995}" }), (218.0, "Micrófono", mv, mm, Part::MicMute, Part::Mic, if mm { "\u{EC54}" } else { "\u{E720}" })] {
            g.text(name, rc(20.0, y, 150.0, 20.0), 13.0, 600, Al::L, WHITE, 0.94);
            let label = if ps == Part::Mic && st.mic.is_none() { "No hay".to_string() } else if mute { "Silenciado".into() } else { format!("{v} %") };
            g.text(&label, rc(CW - 120.0, y, 100.0, 20.0), 12.0, 400, Al::R, if mute { red } else { WHITE }, 0.8);
            if c.hover == Some(pm) { g.fill(spot(pm, n), 8.0, WHITE, 0.14) }
            g.text(i, spot(pm, n), 16.0, ICONS, Al::C, if mute { red } else { WHITE }, 0.95);
            let r = spot(ps, n);
            for k in 0..48 {
                let x = r.left + 2.0 + k as f32 * ((r.right - r.left - 4.0) / 47.0);
                let lit = v > 0 && k as f32 <= v as f32 / 100.0 * 47.0;
                g.line(x, y + 29.0, x, y + 45.0, 2.4, if lit && !mute { ac } else { WHITE }, if lit { if mute { 0.4 } else { 1.0 } } else { 0.18 });
            }
        }
        if n > 0 {
            g.text("Reproducir en", rc(20.0, 282.0, 200.0, 20.0), 13.0, 600, Al::L, WHITE, 0.94);
            for (k, (id, name)) in st.outs.iter().take(n).enumerate() {
                let (r, sel) = (spot(Part::Out(k), n), *id == st.out);
                if sel || c.hover == Some(Part::Out(k)) { g.fill(r, 10.0, WHITE, if sel { 0.13 } else { 0.07 }) }
                g.text("\u{E7F5}", rc(r.left + 8.0, r.top, 24.0, 32.0), 14.0, ICONS, Al::C, if sel { ac } else { WHITE }, if sel { 1.0 } else { 0.7 });
                g.text(name, rc(r.left + 40.0, r.top, r.right - r.left - 74.0, 32.0), 12.5, if sel { 600 } else { 400 }, Al::L, WHITE, if sel { 0.97 } else { 0.75 });
                if sel { g.text("\u{E73E}", rc(r.right - 32.0, r.top, 24.0, 32.0), 12.0, ICONS, Al::C, ac, 1.0) }
            }
        }
        for (p, i, t) in [(Part::Net, "\u{E774}", st.net.as_ref().map_or("Sin conexión", |n| n.1.as_str())), (Part::Blue, "\u{E702}", "Bluetooth"), (Part::Quick, "\u{E9E9}", "Más controles"), (Part::Settings, "\u{E713}", "Configuración"), (Part::Own, "\u{E790}", "Tamaños y ajustes de Bruma")] {
            let r = spot(p, n);
            g.fill(r, 13.0, WHITE, if c.hover == Some(p) { 0.18 } else { 0.08 });
            g.text(i, rc(r.left + 10.0, r.top, 24.0, r.bottom - r.top), 16.0, ICONS, Al::C, ac, 1.0);
            g.text(t, rc(r.left + 42.0, r.top, r.right - r.left - 50.0, r.bottom - r.top), 12.5, 500, Al::L, WHITE, 0.94);
        }
        g.end(c.hwnd, x, y, 1.0);
        let m = MARGIN as f32;
        c.glass.panel(m, m, pw as f32, ph as f32, rad * s);
        unsafe { let _ = SetWindowPos(c.glass.hwnd, None, x - MARGIN, y - MARGIN, pw + 2 * MARGIN, ph + 2 * MARGIN, SWP_NOZORDER | SWP_NOACTIVATE); }
    }
    fn slide(&mut self, p: Part, x: f32) {
        let r = spot(p, 0);
        let v = ((x - r.left - 2.0) / (r.right - r.left - 4.0) * 100.0).round().clamp(0.0, 100.0) as u8;
        if p == Part::Vol { self.status.vol = v; self.status.mute = false; let _ = self.cmd.send(Cmd::Vol(v)); }
        else if let Some(m) = &mut self.status.mic { m.0 = v; let _ = self.cmd.send(Cmd::Mic(v)); }
        self.paint_center();
        self.paint_bar();
    }
    fn nudge(&mut self, up: bool) {
        self.status.vol = if up { (self.status.vol + 2).min(100) } else { self.status.vol.saturating_sub(2) };
        let _ = self.cmd.send(Cmd::Vol(self.status.vol));
        self.paint_bar();
        self.paint_center();
    }
}
/// Máximo de salidas de sonido visibles a la vez.
const OUTS: usize = 6;
fn extra(n: usize) -> f32 { if n == 0 { 0.0 } else { 30.0 + n as f32 * 34.0 } }
fn spot(p: Part, n: usize) -> D2D_RECT {
    let t = 284.0 + extra(n);
    let half = (CW - 34.0) / 2.0;
    match p {
        Part::Prev => rc(CW / 2.0 - 66.0, 106.0, 36.0, 32.0), Part::Play => rc(CW / 2.0 - 18.0, 106.0, 36.0, 32.0), Part::Next => rc(CW / 2.0 + 30.0, 106.0, 36.0, 32.0),
        Part::Mute => rc(14.0, 182.0, 30.0, 26.0), Part::Vol => rc(52.0, 180.0, CW - 72.0, 30.0),
        Part::MicMute => rc(14.0, 242.0, 30.0, 26.0), Part::Mic => rc(52.0, 240.0, CW - 72.0, 30.0),
        Part::Net => rc(12.0, t, half, 45.0), Part::Blue => rc(22.0 + half, t, half, 45.0),
        Part::Quick => rc(12.0, t + 55.0, half, 45.0), Part::Settings => rc(22.0 + half, t + 55.0, half, 45.0),
        Part::Own => rc(12.0, t + 110.0, CW - 24.0, 45.0),
        Part::Out(i) => rc(12.0, 306.0 + i as f32 * 34.0, CW - 24.0, 32.0),
    }
}
#[allow(non_camel_case_types)]
type D2D_RECT = windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
fn part_at(x: f32, y: f32, n: usize) -> Option<Part> {
    [Part::Prev, Part::Play, Part::Next, Part::Mute, Part::Vol, Part::MicMute, Part::Mic, Part::Net, Part::Blue, Part::Quick, Part::Settings, Part::Own].into_iter().chain((0..n).map(Part::Out)).find(|&p| { let r = spot(p, n); x >= r.left && x < r.right && y >= r.top && y < r.bottom })
}

pub unsafe fn bar_proc(a: &mut App, h: HWND, m: u32, w: WPARAM, l: LPARAM, x: f32) -> LRESULT {
    let x = x / a.cfg.bar_k;
    let at = |a: &App| a.bar.as_ref().and_then(|b| b.spots.iter().find(|s| x >= s.1 && x < s.1 + s.2).map(|s| s.0));
    match m {
        WM_MOUSEMOVE => { let k = at(a); if let Some(b) = &mut a.bar { if b.hover != k { b.hover = k; a.paint_bar() } } }
        WM_MOUSELEAVE => { if let Some(b) = &mut a.bar { b.hover = None } a.paint_bar() }
        WM_LBUTTONUP => match at(a) {
            Some(Hot::Menu) => { let _ = PostMessageW(Some(a.ctrl), M_MENU, WPARAM(0), LPARAM(-1)); }
            Some(Hot::Play) => { let _ = a.cmd.send(Cmd::Play); }
            Some(Hot::Song | Hot::Vol | Hot::Panel) => a.toggle_center(),
            Some(Hot::Spaces) => a.toggle_spaces(),
            Some(Hot::Tray) => a.peek_taskbar(),
            Some(Hot::Mic) => if let Some(v) = &mut a.status.mic { v.1 = !v.1; let _ = a.cmd.send(Cmd::MicMute(v.1)); a.paint_bar(); a.paint_center() },
            Some(Hot::Net) => shell::open("ms-settings:network-status"),
            Some(Hot::Battery) => shell::open("ms-settings:powersleep"),
            Some(Hot::Find) => a.toggle_search(),
            Some(Hot::Clock) => press(&[VK_LWIN, VK_N]),
            None => {}
        },
        WM_MBUTTONUP => if at(a) == Some(Hot::Vol) { a.status.mute = !a.status.mute; let _ = a.cmd.send(Cmd::Mute(a.status.mute)); a.paint_bar() },
        WM_MOUSEWHEEL => a.nudge(((w.0 >> 16) as i16) > 0),
        WM_RBUTTONUP => { let _ = PostMessageW(Some(a.ctrl), M_MENU, WPARAM(0), LPARAM(-1)); }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
pub unsafe fn center_proc(a: &mut App, h: HWND, m: u32, w: WPARAM, l: LPARAM, x: f32, y: f32) -> LRESULT {
    let ctrl = a.ctrl;
    let n = a.status.outs.len().min(OUTS);
    let Some(c) = &mut a.center else { return DefWindowProcW(h, m, w, l) };
    if c.hwnd != h { return DefWindowProcW(h, m, w, l) }
    match m {
        WM_ACTIVATE => if w.0 & 0xffff == 0 { let _ = PostMessageW(Some(ctrl), M_CLOSE, WPARAM(h.0 as usize), LPARAM(0)); },
        WM_KEYDOWN if w.0 as u16 == VK_ESCAPE.0 => a.close_center(),
        WM_MOUSEMOVE => if let Some(d) = c.drag { a.slide(d, x) } else { let k = part_at(x, y, n); if c.hover != k { c.hover = k; a.paint_center() } },
        WM_MOUSELEAVE => { c.hover = None; a.paint_center() }
        WM_LBUTTONDOWN => if let Some(p @ (Part::Vol | Part::Mic)) = part_at(x, y, n) { c.drag = Some(p); SetCapture(h); a.slide(p, x) },
        WM_CAPTURECHANGED => c.drag = None,
        WM_LBUTTONUP => {
            if c.drag.take().is_some() { let _ = ReleaseCapture(); return LRESULT(0) }
            match part_at(x, y, n) {
                Some(Part::Prev) => { let _ = a.cmd.send(Cmd::Prev); }
                Some(Part::Play) => { let _ = a.cmd.send(Cmd::Play); }
                Some(Part::Next) => { let _ = a.cmd.send(Cmd::Next); }
                Some(Part::Mute) => { a.status.mute = !a.status.mute; let _ = a.cmd.send(Cmd::Mute(a.status.mute)); a.paint_center(); a.paint_bar() }
                Some(Part::MicMute) => if let Some(v) = &mut a.status.mic { v.1 = !v.1; let _ = a.cmd.send(Cmd::MicMute(v.1)); a.paint_center(); a.paint_bar() },
                Some(Part::Net) => { shell::open("ms-settings:network-status"); a.close_center() }
                Some(Part::Blue) => { shell::open("ms-settings:bluetooth"); a.close_center() }
                Some(Part::Settings) => { shell::open("ms-settings:"); a.close_center() }
                Some(Part::Out(k)) => if let Some((id, _)) = a.status.outs.get(k).cloned() { let _ = a.cmd.send(Cmd::Out(id.clone())); a.status.out = id; a.paint_center() },
                Some(Part::Own) => { a.close_center(); a.open_settings() }
                Some(Part::Quick) => { a.close_center(); press(&[VK_LWIN, VK_A]) }
                _ => {}
            }
        }
        WM_MOUSEWHEEL => a.nudge(((w.0 >> 16) as i16) > 0),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
