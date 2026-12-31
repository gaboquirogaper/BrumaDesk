//! La tecla Windows trae la barra y el dock por encima de un juego o video a pantalla completa.
use super::*;
use std::time::Instant;

/// Segundos que siguen a la vista si no se usan.
const REST: f32 = 6.0;
pub struct Call { game: HWND, born: Instant, used: Instant }
#[derive(Default)]
pub struct Key { down: bool, wait: u8 }

/// Qué hacer con la barra traída, según lo que pasa en este momento.
#[derive(PartialEq, Debug)]
pub enum Next { Keep, Rest, End }
/// `front`: 0 un panel de Windows o de Bruma, 1 el juego, 2 otra app.
fn next(front: u8, over: bool, click: bool, idle: f32) -> Next {
    match front {
        2 => Next::End,
        0 => Next::Keep,
        _ if over => Next::Keep,
        _ if click || idle > REST => Next::End,
        _ => Next::Rest,
    }
}

/// Inicio y la búsqueda de Windows tienen título como una app, pero no lo son.
fn start_menu(h: HWND) -> bool { shell::class_of(h) == "Windows.UI.Core.CoreWindow" }
fn other_app(h: HWND) -> bool { !start_menu(h) && shell::is_app_window(h) }

impl App {
    fn open_panel(&self) -> bool { self.finder.is_some() || self.center.is_some() || self.over.is_some() || self.spaces.is_some() || self.settings.is_some() }
    /// La tecla Windows se consulta solo con algo a pantalla completa. Devuelve true en cada pulsación nueva.
    fn win_pressed(&mut self) -> bool { unsafe {
        let k = GetAsyncKeyState(VK_LWIN.0 as i32) | GetAsyncKeyState(VK_RWIN.0 as i32);
        let down = k < 0;
        let new = (down && !self.key.down) || (k & 1 != 0 && !self.key.down);
        self.key.down = down;
        new
    } }
    /// Al recuperar el foco, un juego "siempre encima" tapa la barra: se vuelve a poner delante.
    fn call_front(&self) { unsafe {
        let (Some(c), Some(b), Some(d)) = (&self.call, &self.bar, &self.dock) else { return };
        let above = |from: HWND| { let mut h = GetWindow(from, GW_HWNDPREV); while let Ok(x) = h { if x == c.game { return true } h = GetWindow(x, GW_HWNDPREV) } false };
        if !above(b.hwnd) && !above(b.glass.hwnd) && !above(d.hwnd) && !above(d.glass.hwnd) { return }
        for h in [Some(b.glass.hwnd), Some(b.hwnd), self.wave.mini, Some(d.glass.hwnd), Some(d.hwnd)].into_iter().flatten() { let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
    } }
    fn call_end(&mut self) { unsafe {
        self.call = None;
        let shown = self.dock.as_ref().is_some_and(|d| d.show);
        if shown { let _ = KillTimer(Some(self.ctrl), 3); } else { SetTimer(Some(self.ctrl), 3, 120, None); }
    } }
    /// Trae la barra y el dock sobre `game`.
    pub fn call_up(&mut self, game: HWND) {
        self.key.wait = 0;
        self.call = Some(Call { game, born: Instant::now(), used: Instant::now() });
        self.tick();
        if !self.anim { self.paint_dock() }
        self.paint_bar();
    }
    /// Llamado por `tick`: mira qué ventana está al frente. Devuelve true mientras la barra deba verse sobre el juego.
    pub fn called(&mut self, full: bool) -> bool { unsafe {
        let fg = HWND(self.fg as _);
        let was = self.dock.as_ref().is_some_and(|d| d.full);
        // Inicio se abrió encima del juego: cuenta como pulsar la tecla, aunque el juego la oculte.
        if self.call.is_none() && was && !full && start_menu(fg) {
            let game = self.game;
            self.call = Some(Call { game, born: Instant::now(), used: Instant::now() });
            self.key.wait = 0;
            SetTimer(Some(self.ctrl), 3, 40, None);
        }
        if full && self.call.is_none() {
            self.game = fg;
            if !was { self.win_pressed(); self.key.wait = 0 }
        }
        if self.call.as_ref().is_some_and(|c| c.game != fg) && other_app(fg) { self.call_end() }
        self.call_front();
        self.call.is_some()
    } }
    /// Cada 120 ms (40 con la barra traída) mientras hay algo a pantalla completa o la barra está traída. Devuelve true si ya se encargó.
    pub fn call_poll(&mut self) -> bool { unsafe {
        if DEMO { return false }
        let full = self.dock.as_ref().is_some_and(|d| d.full);
        if self.call.is_none() {
            if !full { return false }
            // Se espera un momento tras soltar la tecla: así Win+Tab o una captura no traen la barra.
            if self.win_pressed() { self.key.wait = 4 }
            else if self.key.wait > 0 && !self.key.down {
                self.key.wait -= 1;
                let fg = GetForegroundWindow();
                if self.key.wait == 0 && fg == self.game { self.call_up(fg) }
            }
            return true;
        }
        let press = self.win_pressed();
        let fg = GetForegroundWindow();
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let over = p.y <= self.px(bar::H * self.cfg.bar_k) || self.over_dock();
        let click = [VK_LBUTTON, VK_RBUTTON].iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0);
        let Some(c) = &self.call else { return false };
        let front = if self.open_panel() || !other_app(fg) { 0 } else if fg == c.game { 1 } else { 2 };
        let old = c.born.elapsed().as_secs_f32() > 0.7;
        let mut n = next(front, over, click && old, c.used.elapsed().as_secs_f32());
        if press && old { n = Next::End }
        match n {
            Next::Keep => if let Some(c) = &mut self.call { c.used = Instant::now() },
            Next::Rest => {}
            Next::End => { self.call = None; self.tick(); self.call_end() }
        }
        if !self.open_panel() { self.call_front() }
        true
    } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cuando_se_va() {
        assert_eq!(next(0, false, true, 99.0), Next::Keep); // Inicio o un panel abierto
        assert_eq!(next(1, true, true, 99.0), Next::Keep); // usando la barra o el dock
        assert_eq!(next(1, false, false, 1.0), Next::Rest);
        assert_eq!(next(1, false, true, 1.0), Next::End); // clic en el juego
        assert_eq!(next(1, false, false, REST + 0.1), Next::End);
        assert_eq!(next(2, true, false, 0.0), Next::End); // ya cambió de app
    }
}
