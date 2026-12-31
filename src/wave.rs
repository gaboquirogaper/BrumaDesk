//! Carátula y ondas de la música. Las ondas siguen el nivel real del sonido que sale por los parlantes.
use super::*;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;

pub const COVER: isize = -11;
const N: usize = 42;
/// Ventanita sobre la barra: así no hay que redibujar la barra entera en cada cuadro.
const MINI: isize = -10;
pub const MW: f32 = 27.0;

#[derive(Default)]
pub struct Wave {
    pub cover: Option<ID2D1Bitmap>, color: Option<Rgb>, title: String, age: u32,
    pub levels: Vec<f32>, meter: Option<(String, IAudioMeterInformation)>, pub mini: Option<HWND>, on: bool, seen: bool, pub at: (f32, f32),
    /// Nivel más alto de los últimos segundos.
    top: f32,
}
unsafe fn meter() -> Result<IAudioMeterInformation> { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)?.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None) }

/// Altura de la onda según el volumen reciente: así se mueve igual con la música fuerte o bajita.
fn scaled(v: f32, top: &mut f32) -> f32 {
    *top = v.max(*top * 0.992).max(0.004);
    (v / *top).clamp(0.0, 1.0).powf(1.8)
}

impl App {
    /// Color de las ondas: el de la carátula, ajustado para que se lea en temas claros.
    pub fn wave_color(&self) -> Rgb { let c = self.wave.color.unwrap_or(self.accent); if self.g.light() { c.map(|v| v * 0.62) } else { c } }
    /// Se llama cuando cambia el estado de la música.
    pub fn song_changed(&mut self) { unsafe {
        let t = self.status.media.as_ref().map(|m| format!("{}|{}", m.0, m.1)).unwrap_or_default();
        if t != self.wave.title { self.wave.title = t; self.wave.age = 0; self.wave.cover = None; self.wave.color = None }
        let on = self.status.media.as_ref().is_some_and(|m| m.2);
        if on && !self.wave.on { self.wave.on = true; SetTimer(Some(self.ctrl), 6, 80, None); }
        if !on { self.wave.on = false } // el temporizador se apaga solo cuando las ondas terminan de bajar
        if self.status.media.is_none() { self.hide_mini() }
        if DEMO { self.wave.levels = (0..N).map(|i| 0.25 + 0.7 * ((i as f32 * 1.7).sin() * (i as f32 * 0.45).cos()).abs()).collect(); if self.wave.cover.is_none() { self.demo_cover() } }
    } }
    fn demo_cover(&mut self) {
        let px: Vec<u8> = (0..96u32 * 96).flat_map(|i| { let (x, y) = (i % 96, i / 96); let sun = (x as i32 - 62).pow(2) + (y as i32 - 44).pow(2) < 150; let hill = y as f32 > 62.0 + (x as f32 / 9.0).sin() * 7.0; if sun { [190, 226, 255, 255] } else if hill { [98, 34, 84, 255] } else { [150 - (y / 3) as u8, 44 + y as u8, 120 + (y * 2) as u8, 255] } }).collect();
        self.cover_ready(&shell::Pixels { px, w: 96, h: 96 });
    }
    /// La app de música suele publicar la carátula un poco después que el título: se pide otra vez.
    pub fn cover_second(&mut self) {
        if self.wave.title.is_empty() || DEMO { return }
        self.wave.age += 1;
        let a = self.wave.age;
        if a == 1 || a == 4 || (self.wave.cover.is_none() && (a == 10 || a == 25)) { let _ = self.jobs.send(Job { id: COVER, path: picture::COVER.into(), size: self.px(72.0), gen: 0 }); }
    }
    pub fn cover_ready(&mut self, p: &shell::Pixels) {
        self.wave.color = shell::vivid(&p.px);
        self.wave.cover = self.g.bitmap(&p.px, p.w, p.h);
    }
    fn hide_mini(&mut self) { unsafe { if let Some(h) = self.wave.mini { if self.wave.seen { let _ = ShowWindow(h, SW_HIDE); self.wave.seen = false } } } }
    /// La barra se acaba de crear encima: las ondas vuelven al frente.
    pub fn mini_front(&mut self) { self.hide_mini(); self.paint_mini() }
    pub fn wave_tick(&mut self) { unsafe {
        let mut v = 0.0;
        if self.wave.on {
            if !DEMO && self.wave.meter.as_ref().is_none_or(|m| m.0 != self.status.out) { self.wave.meter = meter().ok().map(|m| (self.status.out.clone(), m)) }
            v = self.wave.meter.as_ref().and_then(|m| m.1.GetPeakValue().ok()).unwrap_or(0.0);
            v = scaled(v, &mut self.wave.top);
            #[cfg(feature = "demo")]
            { v = v.max(demo::level()) }
        }
        let l = &mut self.wave.levels;
        l.resize(N, 0.0);
        l.remove(0);
        l.push(v);
        let still = !self.wave.on && l.iter().all(|v| *v < 0.01);
        if still { let _ = KillTimer(Some(self.ctrl), 6); self.wave.meter = None }
        self.paint_mini();
        self.paint_center();
    } }
    pub fn paint_mini(&mut self) { unsafe {
        let shown = self.bar.as_ref().is_some_and(|b| b.shown) && self.status.media.is_some();
        if !shown || self.wave.at.0 <= 0.0 { self.hide_mini(); return }
        if self.wave.mini.is_none() {
            let Ok(h) = self.window(MINI, true) else { return };
            SetWindowLongPtrW(h, GWL_EXSTYLE, GetWindowLongPtrW(h, GWL_EXSTYLE) | WS_EX_TRANSPARENT.0 as isize);
            self.wave.mini = Some(h);
        }
        let (h, real, c) = (self.wave.mini.unwrap(), self.g.scale, self.wave_color());
        self.g.scale = real * self.cfg.bar_k;
        let (w, ph) = (self.px(MW), self.px(bar::H));
        if self.g.begin(w, ph) {
            let n = self.wave.levels.len();
            for k in 0..7 {
                let v = if n > 7 { self.wave.levels[n - 7 + k] } else { 0.0 };
                let t = 3.0 + v * 15.0;
                self.g.fill(rc(k as f32 * 3.9, (bar::H - t) / 2.0, 2.4, t), 1.2, c, 1.0);
            }
            self.g.end(h, (self.wave.at.0 * self.g.scale) as i32, 0, 1.0);
        }
        self.g.scale = real;
        if !self.wave.seen { self.wave.seen = true; let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); }
    } }
}
impl Wave {
    /// Ondas grandes del centro de control.
    pub fn draw(&self, g: &Gfx, c: Rgb, r: windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F) {
        let step = (r.right - r.left) / N as f32;
        for k in 0..N {
            let t = 3.0 + self.levels.get(k).copied().unwrap_or(0.0) * (r.bottom - r.top - 3.0);
            g.fill(rc(r.left + k as f32 * step, (r.top + r.bottom - t) / 2.0, step - 2.4, t), 1.6, c, 0.45 + 0.55 * k as f32 / N as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ondas_a_cualquier_volumen() {
        for k in [1.0, 0.04] {
            let mut top = 0.0;
            let v: Vec<f32> = [0.5, 1.0, 0.6, 0.9, 0.3].map(|p| scaled(p * k, &mut top)).to_vec();
            assert!(v[1] == 1.0 && v[2] < 0.45 && v[3] > 0.8 && v[4] < 0.2, "{v:?}");
        }
        assert_eq!(scaled(0.0, &mut 0.0), 0.0);
    }
}
