//! Vista rápida (barra espaciadora). Es un proceso aparte: al cerrarse devuelve toda la memoria de fotos, PDF y video.
use super::*;
use crate::shell::Pixels;
use std::io::{Read, Write};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;

const HEADER: f32 = 50.0;
const PAD: f32 = 12.0;
const FOOT: f32 = 50.0;
const M_READY: u32 = WM_APP + 1;
const M_PLAYER: u32 = WM_APP + 2;
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Photo, Pdf, Video, Audio, Text, Other }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hot { Prev, Next, Open, Close, Play, Seek, PageUp, PageDown }
enum Body { Pic(Pixels, u32), Text(Vec<String>), Card(Option<Pixels>, Vec<String>) }
struct Ask { gen: u32, path: String, kind: Kind, page: u32, fit: (u32, u32), icon: i32 }
static OUT: Mutex<Option<(u32, Body)>> = Mutex::new(None);

struct View {
    hwnd: HWND, vid: HWND, g: Gfx, comp: Option<Comp>, glass: Glass, accent: Rgb, work: RECT, paths: Vec<String>, at: usize, gen: u32, ask: mpsc::Sender<Ask>,
    kind: Kind, body: Option<Body>, pic: Option<ID2D1Bitmap>, page: u32, pages: u32, scroll: usize, w: f32, h: f32, x: i32, y: i32, hover: Option<Hot>, drag: bool,
    player: Option<IMFPMediaPlayer>, playing: bool, len: i64, pos: i64, live: bool,
}
struct Hold(UnsafeCell<Option<View>>);
unsafe impl Sync for Hold {}
static VIEW: Hold = Hold(UnsafeCell::new(None));
fn view() -> Option<&'static mut View> { unsafe { (*VIEW.0.get()).as_mut() } }

fn kind(path: &str) -> Kind {
    if std::path::Path::new(path).is_dir() { return Kind::Other }
    match path.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default().as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "heic" | "avif" | "ico" | "jfif" => Kind::Photo,
        "pdf" => Kind::Pdf,
        "mp4" | "mov" | "m4v" | "mkv" | "webm" | "avi" | "wmv" | "3gp" | "mpg" | "mpeg" | "mts" | "m2ts" => Kind::Video,
        "mp3" | "wav" | "m4a" | "aac" | "flac" | "wma" | "ogg" | "opus" => Kind::Audio,
        "txt" | "md" | "csv" | "log" | "json" | "xml" | "ini" | "srt" | "vtt" | "html" | "css" | "js" | "ts" | "py" | "rs" | "yml" | "yaml" | "toml" | "bat" | "ps1" => Kind::Text,
        _ => Kind::Other,
    }
}
fn size_text(n: u64) -> String { let (mut v, mut u) = (n as f64, 0); while v >= 1000.0 && u < 4 { v /= 1024.0; u += 1 } if u == 0 { format!("{n} bytes") } else { format!("{v:.1} {}", ["", "KB", "MB", "GB", "TB"][u]) } }
fn clock(t: i64) -> String { let s = t.max(0) / 10_000_000; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
/// Está solo en la nube: abrirlo aquí lo descargaría.
fn cloud(path: &str) -> bool { unsafe { let a = windows::Win32::Storage::FileSystem::GetFileAttributesW(&HSTRING::from(path)); a != u32::MAX && a & (0x1000 | 0x40000 | 0x400000) != 0 } }

fn text(path: &str) -> std::io::Result<Vec<String>> {
    let mut b = vec![];
    std::fs::File::open(path)?.take(96 * 1024).read_to_end(&mut b)?;
    let t = if b.starts_with(&[0xff, 0xfe]) { String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { String::from_utf8_lossy(&b).into_owned() };
    // Las líneas largas se parten para que se puedan leer completas.
    let mut out = vec![];
    for l in t.trim_start_matches('\u{feff}').lines() {
        let c: Vec<char> = l.replace('\t', "    ").chars().collect();
        if c.is_empty() { out.push(String::new()) }
        for p in c.chunks(96) { out.push(p.iter().collect()) }
        if out.len() > 1500 { break }
    }
    Ok(out)
}
fn card(a: &Ask, note: &str) -> Body {
    let mut v = vec![];
    if !note.is_empty() { v.push(note.to_string()) }
    if let Ok(m) = std::fs::metadata(&a.path) {
        if m.is_dir() { let n = std::fs::read_dir(&a.path).map_or(0, |d| d.count()); v.push(if n == 1 { "Carpeta con 1 elemento".into() } else { format!("Carpeta con {n} elementos") }) } else { v.push(size_text(m.len())) }
    }
    Body::Card(shell::icon(&a.path, a.icon, false), v)
}
fn load(a: &Ask) -> Body {
    if cloud(&a.path) { return card(a, "Está solo en la nube. Ábrelo para descargarlo.") }
    match a.kind {
        Kind::Photo => picture::photo(&a.path, a.fit).map(|p| Body::Pic(p, 1)).unwrap_or_else(|_| card(a, "No se pudo leer la imagen")),
        Kind::Pdf => picture::page(&a.path, a.page, a.fit).map(|(p, n)| Body::Pic(p, n)).unwrap_or_else(|_| card(a, "Este PDF está protegido o dañado")),
        Kind::Text => text(&a.path).map(Body::Text).unwrap_or_else(|_| card(a, "No se pudo leer el archivo")),
        _ => card(a, ""),
    }
}

#[implement(IMFPMediaPlayerCallback)]
struct Events(isize);
impl IMFPMediaPlayerCallback_Impl for Events_Impl {
    fn OnMediaPlayerEvent(&self, e: *const MFP_EVENT_HEADER) { unsafe { if let Some(e) = e.as_ref() { let _ = PostMessageW(Some(HWND(self.0 as _)), M_PLAYER, WPARAM(e.eEventType.0 as usize), LPARAM(e.hrEvent.0 as isize)); } } }
}
/// Se busca al momento: así Bruma no carga el reproductor ni depende de que Windows lo tenga (ediciones N).
unsafe fn player(path: &str, vid: HWND, hwnd: HWND) -> Result<IMFPMediaPlayer> {
    type Make = unsafe extern "system" fn(PCWSTR, BOOL, i32, *mut std::ffi::c_void, HWND, *mut *mut std::ffi::c_void) -> HRESULT;
    let l = LoadLibraryExW(w!("mfplay.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
    let f: Make = std::mem::transmute(GetProcAddress(l, s!("MFPCreateMediaPlayer")).ok_or(E_NOTIMPL)?);
    let cb: IMFPMediaPlayerCallback = Events(hwnd.0 as isize).into();
    let mut p = std::ptr::null_mut();
    let path = HSTRING::from(path);
    f(PCWSTR(path.as_ptr()), BOOL(1), 0, cb.as_raw(), vid, &mut p).ok()?;
    Ok(IMFPMediaPlayer::from_raw(p))
}

impl View {
    fn px(&self, v: f32) -> i32 { (v * self.g.scale).round() as i32 }
    fn foot(&self) -> f32 { if matches!(self.kind, Kind::Video | Kind::Audio) && self.player.is_some() { FOOT } else { 0.0 } }
    fn room(&self) -> (f32, f32) { let s = self.g.scale; ((self.work.right - self.work.left) as f32 / s * 0.74, (self.work.bottom - self.work.top) as f32 / s * 0.84 - HEADER - PAD) }
    fn stop(&mut self) { unsafe {
        if let Some(p) = self.player.take() { let _ = p.Shutdown(); }
        let _ = ShowWindow(self.vid, SW_HIDE);
        (self.playing, self.len, self.pos) = (false, 0, 0);
        let _ = KillTimer(Some(self.hwnd), 1);
    } }
    fn go(&mut self, step: isize) {
        let n = self.paths.len() as isize;
        self.at = (self.at as isize + step).rem_euclid(n) as usize;
        self.show();
        unsafe { if let Ok(c) = FindWindowW(CONTROL, None) { let _ = PostMessageW(Some(c), M_PICK, WPARAM(self.at), LPARAM(0)); } }
    }
    fn show(&mut self) {
        self.stop();
        (self.body, self.pic, self.page, self.pages, self.scroll) = (None, None, 0, 1, 0);
        self.kind = kind(&self.paths[self.at]);
        if matches!(self.kind, Kind::Video | Kind::Audio) && !cloud(&self.paths[self.at]) {
            match unsafe { player(&self.paths[self.at], self.vid, self.hwnd) } { Ok(p) => { self.player = Some(p); if self.kind == Kind::Video { if !self.live { self.size(900.0, 506.0) } self.paint(); return } } Err(_) => self.kind = Kind::Other }
        }
        self.load();
        if !self.live { self.size(560.0, 360.0) }
        self.paint();
    }
    fn load(&mut self) {
        self.gen += 1;
        let (w, h) = self.room();
        let _ = self.ask.send(Ask { gen: self.gen, path: self.paths[self.at].clone(), kind: self.kind, page: self.page, fit: (self.px(w) as u32, self.px(h) as u32), icon: self.px(160.0) });
    }
    /// Ajusta la ventana al contenido, centrada.
    fn size(&mut self, w: f32, h: f32) {
        let (mw, mh) = self.room();
        let foot = self.foot();
        let k = (mw / w).min((mh - foot) / h).min(1.0);
        self.w = (w * k + 2.0 * PAD).max(500.0);
        self.h = h * k + HEADER + PAD + foot;
        self.x = (self.work.left + self.work.right - self.px(self.w)) / 2;
        self.y = (self.work.top + self.work.bottom - self.px(self.h)) / 2;
    }
    fn inner(&self) -> (f32, f32, f32, f32) { (PAD, HEADER, self.w - 2.0 * PAD, self.h - HEADER - PAD - self.foot()) }
    fn ready(&mut self) {
        let Some((gen, b)) = OUT.lock().unwrap().take() else { return };
        if gen != self.gen { return }
        let s = self.g.scale;
        match &b {
            Body::Pic(p, n) => { self.pages = *n; self.pic = self.g.bitmap(&p.px, p.w, p.h); self.size(p.w as f32 / s, p.h as f32 / s) }
            Body::Text(l) => self.size(760.0, (l.len() as f32 * 19.0 + 24.0).clamp(160.0, 640.0)),
            Body::Card(p, _) => { self.pic = p.as_ref().and_then(|p| self.g.bitmap(&p.px, p.w, p.h)); self.size(560.0, if self.kind == Kind::Audio { 260.0 } else { 320.0 }) }
        }
        // El mapa de bits ya tiene su copia.
        self.body = Some(match b { Body::Pic(_, n) => Body::Pic(Pixels { px: vec![], w: 0, h: 0 }, n), Body::Card(_, t) => Body::Card(None, t), t => t });
        self.paint();
    }
    fn spot(&self, h: Hot) -> windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
        let (w, y) = (self.w, self.h - FOOT);
        match h {
            Hot::Close => rc(w - 46.0, 8.0, 34.0, 34.0), Hot::Open => rc(w - 118.0, 8.0, 68.0, 34.0),
            Hot::Next => rc(w - 158.0, 8.0, 34.0, 34.0), Hot::Prev => rc(w - 194.0, 8.0, 34.0, 34.0),
            Hot::PageDown => rc(w - 238.0, 8.0, 34.0, 34.0), Hot::PageUp => rc(w - 274.0, 8.0, 34.0, 34.0),
            Hot::Play => rc(12.0, y + 6.0, 38.0, 38.0), Hot::Seek => rc(60.0, y + 8.0, w - 190.0, 34.0),
        }
    }
    fn hot(&self, x: f32, y: f32) -> Option<Hot> {
        let mut v = vec![Hot::Close, Hot::Open];
        if self.paths.len() > 1 { v.extend([Hot::Prev, Hot::Next]) }
        if self.pages > 1 { v.extend([Hot::PageUp, Hot::PageDown]) }
        if self.foot() > 0.0 { v.extend([Hot::Play, Hot::Seek]) }
        v.into_iter().find(|&h| { let r = self.spot(h); x >= r.left && x < r.right && y >= r.top && y < r.bottom })
    }
    fn paint(&mut self) {
        let (pw, ph) = (self.px(self.w), self.px(self.h));
        if !self.g.begin(pw, ph) { return }
        let (ac, w, h, rad) = (self.accent, self.w, self.h, self.g.rad);
        let all = rc(0.0, 0.0, w, h);
        self.g.fill(all, rad, VEIL, 0.5);
        self.g.rim(all, rad);
        let name = shell::file_name(&self.paths[self.at]).to_string();
        let left = if self.pages > 1 { 360.0 } else if self.paths.len() > 1 { 210.0 } else { 134.0 };
        self.g.text(&name, rc(18.0, 8.0, w - left - 18.0, 34.0), 14.5, 600, Al::L, WHITE, 0.97);
        if self.pages > 1 { self.g.text(&format!("{} de {}", self.page + 1, self.pages), rc(w - 354.0, 8.0, 76.0, 34.0), 12.5, 400, Al::R, WHITE, 0.75) }
        for (k, i) in [(Hot::PageUp, "\u{E70E}"), (Hot::PageDown, "\u{E70D}"), (Hot::Prev, "\u{E76B}"), (Hot::Next, "\u{E76C}"), (Hot::Open, "Abrir"), (Hot::Close, "\u{E8BB}")] {
            if (matches!(k, Hot::PageUp | Hot::PageDown) && self.pages < 2) || (matches!(k, Hot::Prev | Hot::Next) && self.paths.len() < 2) { continue }
            let r = self.spot(k);
            if self.hover == Some(k) || k == Hot::Open { self.g.fill(r, 9.0, WHITE, if self.hover == Some(k) { 0.2 } else { 0.1 }) }
            self.g.text(i, r, 13.0, if k == Hot::Open { 600 } else { ICONS }, Al::C, WHITE, 0.95);
        }
        let (ix, iy, iw, ih) = self.inner();
        match &self.body {
            Some(Body::Pic(..)) => if let Some(b) = &self.pic { self.g.cover(b, rc(ix, iy, iw, ih), 8.0, false) },
            Some(Body::Text(l)) => {
                self.g.fill(rc(ix, iy, iw, ih), 10.0, WHITE, 0.07);
                self.g.clip(rc(ix, iy + 6.0, iw, ih - 12.0));
                let n = (ih / 19.0) as usize + 1;
                for (k, t) in l.iter().skip(self.scroll).take(n).enumerate() { self.g.text(t, rc(ix + 16.0, iy + 10.0 + k as f32 * 19.0, iw - 32.0, 19.0), 13.0, 400, Al::L, WHITE, 0.94) }
                self.g.unclip();
            }
            Some(Body::Card(_, t)) => {
                let z = if self.kind == Kind::Audio { 120.0 } else { 150.0 };
                if let Some(b) = &self.pic { self.g.image(b, w / 2.0 - z / 2.0, iy + 14.0, z, 1.0) }
                for (k, l) in t.iter().enumerate() { self.g.text(l, rc(ix, iy + z + 30.0 + k as f32 * 24.0, iw, 24.0), 14.0, 400, Al::C, WHITE, 0.85) }
            }
            None => if self.kind != Kind::Video { self.g.text("Cargando…", rc(ix, iy, iw, ih), 14.0, 400, Al::C, WHITE, 0.7) } else { self.g.fill(rc(ix, iy, iw, ih), 0.0, [0.0; 3], 1.0) },
        }
        if self.foot() > 0.0 {
            let r = self.spot(Hot::Play);
            self.g.fill(r, 19.0, ac, if self.hover == Some(Hot::Play) { 1.0 } else { 0.88 });
            let on = on(ac);
            self.g.text(if self.playing { "\u{E769}" } else { "\u{E768}" }, r, 15.0, ICONS, Al::C, on, 1.0);
            let r = self.spot(Hot::Seek);
            let t = if self.len > 0 { (self.pos as f32 / self.len as f32).clamp(0.0, 1.0) } else { 0.0 };
            for k in 0..72 { let p = k as f32 / 71.0; let x = r.left + p * (r.right - r.left); self.g.line(x, r.top + 10.0, x, r.bottom - 10.0, 2.4, if p <= t && self.len > 0 { ac } else { WHITE }, if p <= t { 1.0 } else { 0.25 }) }
            self.g.text(&format!("{} / {}", clock(self.pos), clock(self.len)), rc(w - 124.0, r.top, 110.0, 34.0), 12.5, 500, Al::R, WHITE, 0.9);
        }
        self.g.end(self.hwnd, self.x, self.y, 1.0);
        let m = MARGIN as f32;
        self.glass.panel(m, m, pw as f32, ph as f32, rad * self.g.scale);
        unsafe {
            let f = SWP_NOACTIVATE | SWP_NOZORDER;
            let _ = SetWindowPos(self.glass.hwnd, None, self.x - MARGIN, self.y - MARGIN, pw + 2 * MARGIN, ph + 2 * MARGIN, f);
            if self.kind == Kind::Video && self.player.is_some() { let _ = SetWindowPos(self.vid, None, self.x + self.px(ix), self.y + self.px(iy), self.px(iw), self.px(ih), f); }
            if !self.live {
                self.live = true;
                let _ = ShowWindow(self.glass.hwnd, SW_SHOWNOACTIVATE);
                activate_window(self.hwnd);
            }
        }
    }
    fn event(&mut self, e: i32, hr: i32) { unsafe {
        let Some(p) = self.player.clone() else { return };
        if hr < 0 || e == MFP_EVENT_TYPE_ERROR.0 {
            self.stop();
            self.kind = Kind::Other;
            self.load();
            return;
        }
        match MFP_EVENT_TYPE(e) {
            MFP_EVENT_TYPE_MEDIAITEM_SET => {
                self.len = p.GetDuration(&GUID::zeroed()).ok().and_then(|v| ticks(&v)).unwrap_or(0);
                if self.kind == Kind::Video {
                    let (mut z, mut r) = (SIZE::default(), SIZE::default());
                    // El segundo tamaño ya trae la proporción correcta (videos girados o con píxeles no cuadrados).
                    let _ = p.GetNativeVideoSize(Some(&mut z), Some(&mut r));
                    let (w, h) = (r.cx.abs().max(1) as f32, r.cy.abs().max(1) as f32);
                    if z.cx > 0 { let k = (900.0 / w.max(h)).max(1.0 / self.g.scale); self.size(w * k, h * k) }
                    let _ = ShowWindow(self.vid, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(self.vid, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
            MFP_EVENT_TYPE_PLAY => { self.playing = true; SetTimer(Some(self.hwnd), 1, 200, None); }
            MFP_EVENT_TYPE_PAUSE => self.playing = false,
            MFP_EVENT_TYPE_PLAYBACK_ENDED => {
                // Vuelve al primer cuadro en vez de quedar en negro.
                (self.playing, self.pos) = (false, 0);
                let _ = KillTimer(Some(self.hwnd), 1);
                let _ = p.SetPosition(&GUID::zeroed(), &PROPVARIANT::from(0i64));
                let _ = p.Pause();
            }
            _ => {}
        }
        self.paint();
    } }
    fn play(&mut self) { unsafe {
        let Some(p) = &self.player else { return };
        if self.playing { let _ = p.Pause(); } else { let _ = p.Play(); }
    } }
    fn seek(&mut self, t: f32) { unsafe {
        let Some(p) = &self.player else { return };
        self.pos = (self.len as f64 * t.clamp(0.0, 1.0) as f64) as i64;
        let _ = p.SetPosition(&GUID::zeroed(), &PROPVARIANT::from(self.pos));
        self.paint();
    } }
    fn turn(&mut self, d: i32) {
        if self.pages > 1 { let n = (self.page as i32 + d).clamp(0, self.pages as i32 - 1) as u32; if n != self.page { self.page = n; self.load() } }
        else if let Some(Body::Text(l)) = &self.body { self.scroll = (self.scroll as i32 + d * 4).clamp(0, l.len().saturating_sub(12) as i32) as usize; self.paint() }
    }
    fn close(&mut self, back: bool) { unsafe {
        self.stop();
        // El teclado vuelve a la caja, para seguir eligiendo con las flechas.
        if back { if let Ok(c) = FindWindowW(CONTROL, None) { let _ = SetForegroundWindow(c); } }
        TerminateProcess(GetCurrentProcess(), 0).ok();
    } }
}
fn ticks(v: &PROPVARIANT) -> Option<i64> { i64::try_from(v).ok().or_else(|| u64::try_from(v).ok().map(|v| v as i64)) }

unsafe extern "system" fn video_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => if let Some(v) = view() { v.play() },
        WM_PAINT | WM_SIZE => {
            if m == WM_PAINT { let mut p = PAINTSTRUCT::default(); BeginPaint(h, &mut p); let _ = EndPaint(h, &p); }
            if let Some(p) = view().and_then(|v| v.player.as_ref()) { let _ = p.UpdateVideo(); }
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(v) = view() else { return DefWindowProcW(h, m, w, l) };
    let s = v.g.scale;
    let (x, y) = ((l.0 & 0xffff) as i16 as f32 / s, ((l.0 >> 16) & 0xffff) as i16 as f32 / s);
    let along = |v: &View| { let r = v.spot(Hot::Seek); (x - r.left) / (r.right - r.left) };
    match m {
        M_READY => v.ready(),
        M_PLAYER => v.event(w.0 as i32, l.0 as i32),
        WM_TIMER => { if let Some(t) = v.player.as_ref().and_then(|p| p.GetPosition(&GUID::zeroed()).ok()).and_then(|p| ticks(&p)) { if v.playing && !v.drag { v.pos = t; v.paint() } } }
        WM_ACTIVATE => if w.0 & 0xffff == 0 && v.live { v.close(false) },
        WM_KEYDOWN => match VIRTUAL_KEY(w.0 as u16) {
            VK_SPACE if l.0 & (1 << 30) != 0 => {} // sigue apretada desde que se abrió
            VK_SPACE | VK_ESCAPE => v.close(true),
            VK_RIGHT if v.paths.len() > 1 => v.go(1),
            VK_LEFT if v.paths.len() > 1 => v.go(-1),
            VK_DOWN | VK_NEXT => v.turn(1),
            VK_UP | VK_PRIOR => v.turn(-1),
            VK_RETURN => { shell::open(&v.paths[v.at]); std::thread::sleep(std::time::Duration::from_millis(400)); v.close(false) }
            _ => {}
        },
        WM_MOUSEMOVE => {
            track(h);
            if v.drag { let t = along(v); v.pos = (v.len as f32 * t.clamp(0.0, 1.0)) as i64; v.paint() }
            else { let k = v.hot(x, y); if k != v.hover { v.hover = k; v.paint() } }
        }
        WM_MOUSELEAVE => { v.hover = None; v.paint() }
        WM_LBUTTONDOWN => if v.hot(x, y) == Some(Hot::Seek) { v.drag = true; SetCapture(h); },
        WM_LBUTTONUP => {
            if v.drag { v.drag = false; let _ = ReleaseCapture(); let t = along(v); v.seek(t); return LRESULT(0) }
            match v.hot(x, y) {
                Some(Hot::Close) => v.close(true), Some(Hot::Prev) => v.go(-1), Some(Hot::Next) => v.go(1),
                Some(Hot::PageUp) => v.turn(-1), Some(Hot::PageDown) => v.turn(1), Some(Hot::Play) => v.play(),
                Some(Hot::Open) => { shell::open(&v.paths[v.at]); std::thread::sleep(std::time::Duration::from_millis(400)); v.close(false) }
                _ => {}
            }
        }
        WM_MOUSEWHEEL => v.turn(if ((w.0 >> 16) as i16) > 0 { -1 } else { 1 }),
        WM_CLOSE => v.close(false),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

/// Lado de Bruma: abre la vista y le pasa la lista de archivos.
pub fn open(paths: &[String], at: usize, accent: Rgb) -> Option<std::process::Child> { unsafe {
    let mut c = std::process::Command::new(std::env::current_exe().ok()?).arg("--vista").stdin(std::process::Stdio::piped()).spawn().ok()?;
    let _ = AllowSetForegroundWindow(c.id());
    let t = format!("{at}|{}|{}|{}\n{}", accent[0], accent[1], accent[2], paths.join("\n"));
    let _ = c.stdin.take()?.write_all(t.as_bytes());
    Some(c)
} }
/// Lado del proceso ayudante.
pub unsafe fn run() -> Result<()> {
    let mut t = String::new();
    let _ = std::io::stdin().read_to_string(&mut t);
    let mut l = t.lines();
    let head: Vec<f32> = l.next().unwrap_or("").split('|').filter_map(|v| v.parse().ok()).collect();
    let paths: Vec<String> = l.map(String::from).collect();
    if head.len() != 4 || paths.is_empty() { return Ok(()) }
    let cfg = std::fs::read_to_string(config::file()).map(|t| Config::parse(&t)).unwrap_or_default();
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    for (n, p) in [(w!("BrumaVista"), proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (w!("BrumaVideo"), video_proc), (w!("BrumaVidrio"), plain_proc)] {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(p), hInstance: inst, lpszClassName: n, hCursor: LoadCursorW(None, IDC_ARROW)?, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() });
    }
    let th = theme::get(&cfg.theme);
    let mut g = Gfx::new(GetDpiForSystem() as f32 / 96.0)?;
    g.skin(th);
    glass::skin(th, cfg.clear);
    let comp = Comp::new()?;
    let glass = Glass::new(&comp, w!("BrumaVidrio"), true)?;
    let accent = [head[1], head[2], head[3]];
    glass.tint(accent);
    let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("BrumaVista"), w!("Vista rápida de Bruma"), WS_POPUP, 0, 0, 10, 10, None, None, Some(inst), None)?;
    let vid = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, w!("BrumaVideo"), w!("Video"), WS_POPUP, 0, 0, 10, 10, Some(hwnd), None, Some(inst), None)?;
    let (tx, rx) = mpsc::channel::<Ask>();
    let to = hwnd.0 as isize;
    std::thread::spawn(move || {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        while let Ok(mut a) = rx.recv() {
            while let Ok(n) = rx.try_recv() { a = n } // si se pasa rápido, solo interesa el último
            let b = load(&a);
            *OUT.lock().unwrap() = Some((a.gen, b));
            let _ = PostMessageW(Some(HWND(to as _)), M_READY, WPARAM(0), LPARAM(0));
        }
    });
    let at = (head[0] as usize).min(paths.len() - 1);
    *VIEW.0.get() = Some(View { hwnd, vid, g, comp: Some(comp), glass, accent, work: work_area(), paths, at, gen: 0, ask: tx, kind: Kind::Other, body: None, pic: None, page: 0, pages: 1, scroll: 0, w: 560.0, h: 400.0, x: 0, y: 0, hover: None, drag: false,
        player: None, playing: false, len: 0, pos: 0, live: false });
    let _ = view().unwrap().comp.is_some();
    view().unwrap().show();
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tipos_y_textos() {
        assert_eq!((kind("C:\\a.b\\X.JPG"), kind("c.PDF"), kind("d.mov"), kind("sin")), (Kind::Photo, Kind::Pdf, Kind::Video, Kind::Other));
        assert_eq!((size_text(12), size_text(1536), size_text(5 << 20)), ("12 bytes".into(), "1.5 KB".into(), "5.0 MB".into()));
        assert_eq!((clock(0), clock(754_000_0000), clock(3_725 * 10_000_000)), ("0:00".into(), "12:34".into(), "1:02:05".into()));
    }
}
