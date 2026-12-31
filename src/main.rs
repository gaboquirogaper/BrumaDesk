#![windows_subsystem = "windows"]
//! Bruma: dock, cajas de carpetas y widgets de vidrio para Windows 11.
//! Las cajas solo MUESTRAN carpetas: Bruma nunca mueve, renombra ni borra archivos.
mod bar;
mod config;
#[cfg(feature = "demo")]
mod demo;
mod call;
mod desk;
mod finder;
#[cfg(test)]
mod fugas;
mod gfx;
mod glass;
mod icons;
mod layout;
mod over;
mod picture;
mod search;
mod settings;
mod shell;
mod spaces;
mod status;
mod system;
mod theme;
mod vista;
mod wave;
mod weather;

use config::*;
use gfx::*;
use glass::*;
use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::sync::{mpsc, Mutex};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const DEMO: bool = cfg!(feature = "demo");
const M_TICK: u32 = WM_APP + 1;
const M_ICON: u32 = WM_APP + 2;
const M_TRAY: u32 = WM_APP + 3;
const M_MENU: u32 = WM_APP + 4;
const M_FOUND: u32 = WM_APP + 5;
const M_INDEX: u32 = WM_APP + 6;
const M_CLOSE: u32 = WM_APP + 7;
const M_STATUS: u32 = WM_APP + 8;
const M_MOVE: u32 = WM_APP + 9;
const M_DRAG: u32 = WM_APP + 10;
const M_HELLO: u32 = WM_APP + 11;
const M_PICK: u32 = WM_APP + 12;
const M_SKY: u32 = WM_APP + 13;
const CONTROL: PCWSTR = if DEMO { w!("BrumaDemoControl") } else { w!("BrumaControl") };
const M_FS: u32 = WM_APP + 100;
const DOCK: isize = 1;
const HEAD: f32 = 42.0;
const TRASH: &str = "shell:RecycleBinFolder";
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const MONTHS: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const DAYS: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];

struct Item { name: String, path: String, icon: Option<ID2D1Bitmap>, asked: bool }
struct BoxData { title: String, path: String, list: bool, folded: bool, full_h: f32, items: Vec<Item>, scroll: f32, reg: u32 }
enum Kind { Clock, Calendar(i32), System, Weather, Box(BoxData), Loose(Item) }
struct Panel { id: isize, kind: Kind, hwnd: HWND, glass: Option<Glass>, x: f32, y: f32, w: f32, h: f32, hover: i32, drag: Option<(bool, f32, f32)> }
struct App1 { path: String, name: String, exe: String, pinned: bool, sep: bool, icon: Option<ID2D1Bitmap>, color: Rgb, wins: Vec<isize>, hop: f32 }
struct Dock { hwnd: HWND, glass: Glass, items: Vec<App1>, w: f32, h: f32, mouse: f32, amp: f32, inside: bool, vis: f32, show: bool, full: bool, down: Option<(usize, f32, bool)>, hover: Option<usize>, near: u32 }
struct Job { id: isize, path: String, size: i32, gen: u32 }
struct Done { id: isize, path: String, px: shell::Pixels }
static DONE: Mutex<Vec<Done>> = Mutex::new(vec![]);

struct App {
    ctrl: HWND, g: Gfx, comp: Comp, cfg: Config, panels: Vec<Panel>, dock: Option<Dock>, jobs: mpsc::Sender<Job>, accent: Rgb, work: RECT, next: isize,
    minute: u16, cpu: f32, times: (u64, u64), names: HashMap<isize, Option<String>>, fg: isize, raised: bool, taskbar_msg: u32, dirty: Vec<isize>, ticks: u32, anim: bool,
    finder: Option<finder::Finder>, queries: mpsc::Sender<(u32, String)>, key_ok: bool, indexer: Option<std::process::Child>,
    behind: Vec<desk::Behind>, hooks: Vec<(u32, HWINEVENTHOOK)>, press: Option<(isize, i32, f32, f32)>,
    bar: Option<bar::Bar>, center: Option<bar::Center>, settings: Option<settings::Settings>, status: status::Status, cmd: mpsc::Sender<status::Cmd>, guard: Option<std::process::Child>, peek: Option<std::time::Instant>,
    /// Color sacado del fondo de pantalla; `accent` es el que manda el tema.
    base: Rgb, wave: wave::Wave, sky: weather::Sky, over: Option<over::Over>, spaces: Option<spaces::Panel2>, editing: bool,
    /// Archivo elegido con un clic, y los que recorre la vista rápida.
    call: Option<call::Call>, key: call::Key, game: HWND,
    pick: Option<(isize, usize)>, shown: Vec<(isize, usize)>, view: Option<std::process::Child>,
}
struct Global(UnsafeCell<Option<App>>);
unsafe impl Sync for Global {}
static APP: Global = Global(UnsafeCell::new(None));
/// Todo el estado vive en el hilo de la interfaz. No se conserva una referencia a través de menús ni diálogos.
fn app() -> Option<&'static mut App> { unsafe { (*APP.0.get()).as_mut() } }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    unsafe {
        let other = FindWindowW(w!("BrumaControl"), None).ok();
        if has("--salir") { if let Some(h) = other { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); } return }
        if has("--guardia") { if let Some(p) = args.get(2).and_then(|v| v.parse().ok()) { bar::guard(p) } return }
        if has("--indexar") {
            let _m = CreateMutexW(None, true, w!("Local\\BrumaIndice"));
            if GetLastError() == ERROR_ALREADY_EXISTS { return }
            let _ = search::build();
            if let Some(h) = other { let _ = PostMessageW(Some(h), M_INDEX, WPARAM(0), LPARAM(0)); }
            return;
        }
        if has("--clima") || has("--ciudad") { weather::helper(&args); return }
        if has("--vista") { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let _ = vista::run(); return }
        if has("--iconos") {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            icons::helper();
            return;
        }
        if has("--elegir-carpeta") || has("--elegir-app") {
            let folder = has("--elegir-carpeta");
            if let (Some(p), Some(h)) = (shell::pick(folder), other) {
                let u: Vec<u16> = p.encode_utf16().collect();
                let c = COPYDATASTRUCT { dwData: if folder { 1 } else { 2 }, cbData: (u.len() * 2) as u32, lpData: u.as_ptr() as _ };
                let _ = AllowSetForegroundWindow(u32::MAX);
                SendMessageW(h, WM_COPYDATA, None, Some(LPARAM(&c as *const _ as isize)));
            }
            return;
        }
        let _m = CreateMutexW(None, true, if DEMO { w!("Local\\BrumaDemo") } else { w!("Local\\BrumaEscritorio") });
        if GetLastError() == ERROR_ALREADY_EXISTS { return }
        let _ = windows::Win32::System::Ole::OleInitialize(None);
        if let Err(e) = run() { MessageBoxW(None, &HSTRING::from(format!("Bruma no pudo iniciar:\n{e}")), w!("Bruma"), MB_ICONERROR); }
    }
}

unsafe fn run() -> Result<()> {
    // Menús oscuros (función sin nombre público de uxtheme; si no existe, el menú sale claro).
    if let Ok(ux) = LoadLibraryW(w!("uxtheme.dll")) {
        if let Some(f) = GetProcAddress(ux, PCSTR(135 as _)) { let f: extern "system" fn(i32) -> i32 = std::mem::transmute(f); f(1); }
    }
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    let control = CONTROL;
    for (name, p) in [(control, ctrl_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (w!("BrumaPanel"), panel_proc), (w!("BrumaVidrio"), plain_proc)] {
        RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(p), hInstance: inst, lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
    }
    #[cfg(feature = "demo")]
    demo::backdrop(inst)?;
    let ctrl = CreateWindowExW(WS_EX_TOOLWINDOW, control, w!("Bruma"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
    let (tx, rx) = mpsc::channel::<Job>();
    let ch = ctrl.0 as isize;
    std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
        let mut icons = icons::Icons::default();
        loop {
            // Sin pedidos durante unos segundos, el ayudante se cierra y devuelve su memoria.
            let j = if icons.active() { match rx.recv_timeout(std::time::Duration::from_secs(5)) { Ok(j) => j, Err(mpsc::RecvTimeoutError::Timeout) => { icons.close(); continue } Err(_) => break } } else { match rx.recv() { Ok(j) => j, Err(_) => break } };
            let quick = j.id == finder::SEARCH;
            if quick && j.gen != search::GEN.load(std::sync::atomic::Ordering::Relaxed) { continue }
            if let Some(px) = icons.get(&j.path, j.size, quick) {
                DONE.lock().unwrap().push(Done { id: j.id, path: j.path, px });
                let _ = PostMessageW(Some(HWND(ch as _)), M_ICON, WPARAM(0), LPARAM(0));
            }
        }
    }).ok();
    let (qtx, qrx) = mpsc::channel::<(u32, String)>();
    std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
        while let Ok(mut q) = qrx.recv() {
            while let Ok(n) = qrx.try_recv() { q = n } // solo interesa lo último escrito
            let r = search::query(&q.1, q.0);
            if q.0 != search::GEN.load(std::sync::atomic::Ordering::Relaxed) { continue }
            *finder::FOUND.lock().unwrap() = Some((q.0, r));
            let _ = PostMessageW(Some(HWND(ch as _)), M_FOUND, WPARAM(0), LPARAM(0));
        }
    }).ok();
    let mut cfg = std::fs::read_to_string(config::file()).map(|t| Config::parse(&t)).unwrap_or_default();
    let work = work_area();
    let scale = GetDpiForSystem() as f32 / 96.0;
    first_run(&mut cfg, work, scale);
    let base = shell::desktop_color().unwrap_or([0.45, 0.72, 1.0]);
    let a = App { ctrl, base, wave: Default::default(), sky: Default::default(), over: None, spaces: None, editing: false, call: None, key: Default::default(), game: HWND::default(), pick: None, shown: vec![], view: None, g: Gfx::new(scale)?, comp: Comp::new()?, cfg, panels: vec![], dock: None, jobs: tx, accent: base, work, next: 2,
        minute: 99, cpu: 0.0, times: (0, 0), names: HashMap::new(), fg: 0, raised: false, taskbar_msg: RegisterWindowMessageW(w!("TaskbarCreated")), dirty: vec![], ticks: 0, anim: false, finder: None, queries: qtx, key_ok: false, indexer: None,
        behind: vec![], hooks: vec![], press: None,
        bar: None, center: None, settings: None, status: Default::default(), cmd: status::start(ch, M_STATUS), guard: None, peek: None };
    *APP.0.get() = Some(a);
    let a = app().unwrap();
    if !DEMO { a.start_guard() }
    #[cfg(feature = "demo")]
    { a.status = demo::status(); a.sky.now = Some(weather::demo()) }
    a.skin();
    if a.cfg.bar { a.bar_on(); a.work = work_area() }
    a.build();
    if DEMO { a.song_changed(); a.paint_bar() }
    if !DEMO { a.tray(NIM_ADD) }
    a.tick();
    a.save();
    if !DEMO { a.hotkey(); a.reindex() }
    if !DEMO && !a.cfg.greeted { let _ = PostMessageW(Some(ctrl), M_HELLO, WPARAM(0), LPARAM(0)); }
    SetTimer(Some(ctrl), 1, 1000, None);
    let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    let _ = UnhookWinEvent(hook);
    Ok(())
}
unsafe extern "system" fn on_event(_: HWINEVENTHOOK, ev: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    if matches!(ev, EVENT_SYSTEM_FOREGROUND | EVENT_SYSTEM_MOVESIZEEND | EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND) {
        if let Some(a) = app() { let _ = PostMessageW(Some(a.ctrl), M_TICK, WPARAM(0), LPARAM(0)); }
    }
}
fn work_area() -> RECT { unsafe { if DEMO { return RECT { left: 0, top: 30, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) } } let mut r = RECT::default(); let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut r as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); r } }
fn known(id: &GUID) -> String { unsafe {
    SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }).unwrap_or_default()
} }

/// Primera vez: copia (solo lee) lo anclado a la barra de tareas y crea dos cajas.
fn first_run(c: &mut Config, work: RECT, s: f32) {
    let right = work.right as f32 / s - 320.0;
    if c.pins.is_empty() {
        c.pins.push(r"C:\Windows\explorer.exe".into());
        let dir = known(&FOLDERID_RoamingAppData) + r"\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar";
        let mut v: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path().display().to_string())
            .filter(|p| p.to_lowercase().ends_with(".lnk") && !shell::target(p).ends_with(r"\explorer.exe") && !p.ends_with("File Explorer.lnk")).collect();
        v.sort();
        c.pins.extend(v);
        c.pins.extend(shell::store_pins());
    }
    let new = c.widgets.is_empty();
    if new {
        for (k, y) in [("reloj", 40.0), ("calendario", 180.0), ("sistema", 460.0)] { c.widgets.push(WidgetCfg { kind: k.into(), x: right, y, on: true }) }
        if c.boxes.is_empty() {
            for (t, id, y, list) in [("Escritorio", &FOLDERID_Desktop, 40.0, false), ("Descargas", &FOLDERID_Downloads, 340.0, true)] {
                c.boxes.push(BoxCfg { x: right - 310.0, y, w: 300.0, h: 290.0, list, folded: false, title: t.into(), path: known(id) });
            }
        }
    }
    // El clima usa internet: siempre empieza apagado.
    if !c.widgets.iter().any(|w| w.kind == "clima") { c.widgets.push(WidgetCfg { kind: "clima".into(), x: right, y: 620.0, on: false }) }
}

impl App {
    fn px(&self, v: f32) -> i32 { (v * self.g.scale).round() as i32 }
    fn window(&self, id: isize, top: bool) -> Result<HWND> { unsafe {
        let mut ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if top { ex |= WS_EX_TOPMOST }
        let h = CreateWindowExW(ex, w!("BrumaPanel"), w!("Bruma"), WS_POPUP, 0, 0, 10, 10, None, None, None, None)?;
        SetWindowLongPtrW(h, GWLP_USERDATA, id);
        Ok(h)
    } }
    fn build(&mut self) {
        for w in self.cfg.widgets.clone() { if w.on { self.add_widget(&w) } }
        for b in self.cfg.boxes.clone() { self.add_box(&b) }
        self.loose_sync();
        self.sink();
        self.build_dock();
    }
    /// Todos los vidrios quedan debajo de todos los contenidos, para que una sombra no tape al panel vecino.
    fn sink(&self) { unsafe {
        for g in self.panels.iter().filter_map(|p| p.glass.as_ref()) { let _ = SetWindowPos(g.hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
    } }
    fn add_widget(&mut self, w: &WidgetCfg) {
        let k = match w.kind.as_str() { "reloj" => Kind::Clock, "calendario" => Kind::Calendar(0), "sistema" => Kind::System, "clima" => Kind::Weather, _ => return };
        let (z, h) = (self.cfg.widget_k, widget_h(&k));
        self.add_panel(k, w.x, w.y, 300.0 * z, h * z);
    }
    fn add_box(&mut self, b: &BoxCfg) {
        let d = BoxData { title: b.title.clone(), path: b.path.clone(), list: b.list, folded: b.folded, full_h: b.h, items: vec![], scroll: 0.0, reg: 0 };
        let i = self.add_panel(Kind::Box(d), b.x, b.y, b.w, if b.folded { HEAD } else { b.h });
        if let Some(i) = i { self.watch(i); self.reload(i) }
    }
    fn add_panel(&mut self, kind: Kind, x: f32, y: f32, w: f32, h: f32) -> Option<usize> { unsafe {
        let id = self.next;
        let glass = if matches!(kind, Kind::Loose(_)) { None } else { let g = Glass::new(&self.comp, w!("BrumaVidrio"), false).ok()?; g.tint(self.accent); Some(g) };
        let hwnd = self.window(id, false).ok()?;
        self.next += 1;
        self.panels.push(Panel { id, kind, hwnd, glass, x, y, w, h, hover: -1, drag: None });
        let i = self.panels.len() - 1;
        self.place(i);
        self.paint(i);
        let p = &self.panels[i];
        let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = SetWindowPos(p.hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, f);
        if let Some(g) = &p.glass { let _ = SetWindowPos(g.hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, f); }
        // Si los paneles están elevados (Win+D), el nuevo también.
        if self.raised { for h in [p.glass.as_ref().map(|g| g.hwnd), Some(p.hwnd)].into_iter().flatten() { let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, f); } }
        Some(i)
    } }
    /// Mantiene el panel dentro del área visible y acomoda su vidrio.
    fn place(&mut self, i: usize) { unsafe {
        let s = self.g.scale;
        let (l, t, r, b) = (self.work.left as f32 / s, self.work.top as f32 / s, self.work.right as f32 / s, self.work.bottom as f32 / s);
        let p = &mut self.panels[i];
        p.x = p.x.min(r - p.w).max(l);
        p.y = p.y.min(b - p.h.min(HEAD)).max(t);
        let (x, y, w, h) = (self.px(self.panels[i].x), self.px(self.panels[i].y), self.px(self.panels[i].w), self.px(self.panels[i].h));
        let p = &self.panels[i];
        // Vidrio y contenido se mueven en una sola operación; por separado se veía temblar uno sobre otro.
        let f = SWP_NOZORDER | SWP_NOACTIVATE;
        let Ok(mut d) = BeginDeferWindowPos(2) else { return };
        if let Some(g) = &p.glass {
            g.panel(MARGIN as f32, MARGIN as f32, w as f32, h as f32, self.g.rad * s * self.zoom(i));
            let Ok(n) = DeferWindowPos(d, g.hwnd, None, x - MARGIN, y - MARGIN, w + 2 * MARGIN, h + 2 * MARGIN, f) else { return };
            d = n;
        }
        if let Ok(n) = DeferWindowPos(d, p.hwnd, None, x, y, 0, 0, f | SWP_NOSIZE) { let _ = EndDeferWindowPos(n); }
    } }
    /// Los widgets se dibujan a escala; las cajas solo cambian el tamaño de sus iconos.
    fn zoom(&self, i: usize) -> f32 { if matches!(self.panels[i].kind, Kind::Box(_) | Kind::Loose(_)) { 1.0 } else { self.cfg.widget_k } }
    fn index(&self, id: isize) -> Option<usize> { self.panels.iter().position(|p| p.id == id) }

    // ───────── Dibujo de paneles ─────────
    fn paint(&mut self, i: usize) {
        let real = self.g.scale;
        let z = self.zoom(i);
        let (x, y, w, h) = { let p = &self.panels[i]; (self.px(p.x), self.px(p.y), self.px(p.w), self.px(p.h)) };
        self.g.scale = real * z;
        if !self.g.begin(w, h) { self.g.scale = real; return }
        let (ac, s, ic) = (self.accent, self.g.scale, self.cfg.box_icon);
        let pick = self.pick;
        let mut ask = vec![];
        let p = &mut self.panels[i];
        let g = &mut self.g;
        let all = rc(0.0, 0.0, w as f32 / s, h as f32 / s);
        let rad = g.rad;
        g.fill(all, rad, WHITE, 0.012); // Casi invisible, pero hace que el panel reciba clics.
        if p.glass.is_some() { g.rim(all, rad) } else if pick.is_some_and(|k| k.0 == p.id) { g.fill(all, 11.0, ac, 0.42) } else if p.hover >= 0 { g.fill(all, 11.0, PAPER, 0.13) }
        let t = unsafe { GetLocalTime() };
        match &mut p.kind {
            Kind::Clock => {
                g.text(&format!("{}:{:02}", t.wHour, t.wMinute), rc(20.0, 8.0, 180.0, 70.0), 54.0, 300, Al::L, WHITE, 0.97);
                g.text(DAYS[t.wDayOfWeek as usize % 7], rc(150.0, 22.0, 130.0, 20.0), 14.0, 600, Al::R, ac, 1.0);
                g.text(&format!("{} de {}", t.wDay, MONTHS[(t.wMonth as usize + 11) % 12]), rc(150.0, 42.0, 130.0, 20.0), 13.0, 400, Al::R, WHITE, 0.72);
                // Trazos del día: 48 medias horas.
                let now = t.wHour as f32 * 2.0 + t.wMinute as f32 / 30.0;
                for k in 0..48 {
                    let x = 22.0 + k as f32 * (256.0 / 47.0);
                    let here = k as f32 <= now && now < k as f32 + 1.0;
                    let top = if here { 86.0 } else if k % 12 == 0 { 91.0 } else { 95.0 };
                    let (c, a) = if here { (WHITE, 1.0) } else if (k as f32) < now { (ac, 0.9) } else { (WHITE, 0.22) };
                    g.line(x, top, x, 110.0, 2.0, c, a);
                }
            }
            Kind::Calendar(off) => {
                let (y, m) = layout::shift_month(t.wYear as i32, t.wMonth as i32, *off);
                let name = MONTHS[(m - 1) as usize];
                g.text(&format!("{}{}", name[..1].to_uppercase(), &name[1..]), rc(20.0, 12.0, 160.0, 28.0), 17.0, 600, Al::L, WHITE, 0.96);
                g.text(&y.to_string(), rc(120.0, 12.0, 90.0, 28.0), 13.0, 400, Al::R, WHITE, 0.55);
                g.text("‹", rc(222.0, 9.0, 28.0, 28.0), 20.0, 400, Al::C, WHITE, if p.hover == 1 { 1.0 } else { 0.55 });
                g.text("›", rc(254.0, 9.0, 28.0, 28.0), 20.0, 400, Al::C, WHITE, if p.hover == 2 { 1.0 } else { 0.55 });
                let cw = 264.0 / 7.0;
                for (k, d) in ["L", "M", "X", "J", "V", "S", "D"].iter().enumerate() { g.text(d, rc(18.0 + k as f32 * cw, 44.0, cw, 20.0), 11.0, 600, Al::C, WHITE, 0.45) }
                let first = layout::first_weekday(y, m);
                for d in 1..=layout::days_in(y, m) {
                    let n = first + d - 1;
                    let (cx, cy) = (18.0 + (n % 7) as f32 * cw, 66.0 + (n / 7) as f32 * 31.0);
                    let today = *off == 0 && d == t.wDay as i32;
                    if today { g.fill(rc(cx + cw / 2.0 - 14.0, cy + 1.0, 28.0, 28.0), 9.0, ac, 0.95) }
                    g.text(&d.to_string(), rc(cx, cy, cw, 30.0), 13.0, if today { 700 } else { 400 }, Al::C, if today { on(ac) } else { WHITE }, if n % 7 > 4 && !today { 0.55 } else { 0.92 });
                }
            }
            Kind::System => {
                let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
                let mut own = PROCESS_MEMORY_COUNTERS_EX::default();
                unsafe { let _ = GlobalMemoryStatusEx(&mut m); let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut own as *mut _ as _, std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32); }
                let gb = |b: u64| b as f64 / 1073741824.0;
                let used = gb(m.ullTotalPhys - m.ullAvailPhys);
                let rows = [("Procesador", self.cpu, String::new()), ("Memoria", m.dwMemoryLoad as f32 / 100.0, format!("{:.1} de {:.0} GB", used, gb(m.ullTotalPhys)))];
                for (k, (n, v, extra)) in rows.iter().enumerate() {
                    let y = 12.0 + k as f32 * 46.0;
                    g.text(n, rc(20.0, y, 110.0, 20.0), 13.0, 600, Al::L, WHITE, 0.92);
                    g.text(extra, rc(110.0, y, 118.0, 20.0), 12.0, 400, Al::R, WHITE, 0.55);
                    g.text(&format!("{:.0} %", v * 100.0), rc(228.0, y, 52.0, 20.0), 13.0, 600, Al::R, WHITE, 0.92);
                    for j in 0..48 {
                        let x = 22.0 + j as f32 * (256.0 / 47.0);
                        let lit = (j as f32) < v * 48.0;
                        let hot = *v > 0.85;
                        g.line(x, y + 24.0, x, y + 35.0, 2.0, if lit { if hot { [1.0, 0.5, 0.35] } else { ac } } else { WHITE }, if lit { 0.95 } else { 0.18 });
                    }
                }
                g.text(&format!("Bruma usa {:.1} MB", own.PrivateUsage as f64 / 1048576.0), rc(20.0, 107.0, 260.0, 20.0), 11.0, 400, Al::L, WHITE, 0.5);
            }
            Kind::Weather => weather::paint(g, &self.sky, self.cfg.city.as_ref().map_or("", |c| &c.0)),
            Kind::Loose(it) => {
                if !it.asked { it.asked = true; ask.push(it.path.clone()) }
                if let Some(im) = &it.icon { g.image(im, (p.w - ic) / 2.0, 6.0, ic, 1.0) }
                for (o, c, a) in [(1.0, [0.0; 3], 0.85), (0.0, PAPER, 1.0)] { g.text(&it.name, rc(3.0 + o * 0.6, ic + 11.0 + o, p.w - 6.0, 22.0), 12.0, 500, Al::C, c, a) }
            }
            Kind::Box(b) => {
                let w = p.w;
                g.fill(rc(18.0, 14.0, 3.0, 14.0), 1.5, ac, 1.0);
                g.text(&b.title, rc(29.0, 6.0, w - 90.0, 30.0), 14.0, 600, Al::L, WHITE, 0.96);
                g.text(&b.items.len().to_string(), rc(w - 60.0, 6.0, 42.0, 30.0), 12.0, 400, Al::R, WHITE, 0.5);
                if !b.folded {
                    g.line(18.0, HEAD - 1.5, w - 18.0, HEAD - 1.5, 1.0, WHITE, 0.10);
                    let max = scroll_max(b, w, p.h, ic);
                    b.scroll = b.scroll.clamp(0.0, max);
                    g.clip(rc(1.0, HEAD, w - 2.0, p.h - HEAD - 8.0));
                    if b.items.is_empty() { g.text("Carpeta vacía", rc(0.0, HEAD, w, p.h - HEAD - 20.0), 13.0, 400, Al::C, WHITE, 0.5) }
                    let (cols, cw, ch) = cells(b.list, w, ic);
                    for (k, it) in b.items.iter_mut().enumerate() {
                        let (x, y) = (10.0 + (k % cols) as f32 * cw, HEAD + 6.0 + (k / cols) as f32 * ch - b.scroll);
                        if y + ch < HEAD || y > p.h { continue }
                        if !it.asked { it.asked = true; ask.push(it.path.clone()) }
                        if pick == Some((p.id, k)) { g.fill(rc(x + 1.0, y + 1.0, cw - 2.0, ch - 2.0), 11.0, ac, 0.34) }
                        else if p.hover == k as i32 { g.fill(rc(x + 1.0, y + 1.0, cw - 2.0, ch - 2.0), 11.0, WHITE, 0.13) }
                        if b.list {
                            if let Some(im) = &it.icon { let q = ch - 10.0; g.image(im, x + 9.0, y + 5.0, q, 1.0) }
                            g.text(&it.name, rc(x + ch + 8.0, y, cw - ch - 18.0, ch), 12.5, 400, Al::L, WHITE, 0.92);
                        } else {
                            if let Some(im) = &it.icon { g.image(im, x + (cw - ic) / 2.0, y + 9.0, ic, 1.0) }
                            g.text(&it.name, rc(x + 6.0, y + ic + 12.0, cw - 12.0, 22.0), 11.5, 400, Al::C, WHITE, 0.92);
                        }
                    }
                    g.unclip();
                    if max > 0.0 {
                        let tr = p.h - HEAD - 24.0;
                        let th = (tr * tr / (tr + max)).max(24.0);
                        g.fill(rc(w - 7.0, HEAD + 6.0 + (tr - th) * b.scroll / max, 3.0, th), 1.5, WHITE, 0.32);
                    }
                }
            }
        }
        let (hwnd, id) = (p.hwnd, p.id);
        g.end(hwnd, x, y, 1.0);
        self.g.scale = real;
        let size = self.px(ic.max(48.0));
        for path in ask { let _ = self.jobs.send(Job { id, path, size, gen: 0 }); }
    }

    // ───────── Cajas ─────────
    fn watch(&mut self, i: usize) { unsafe {
        let (ctrl, id) = (self.ctrl, self.panels[i].id);
        if let Kind::Box(b) = &mut self.panels[i].kind {
            if b.reg != 0 { let _ = SHChangeNotifyDeregister(b.reg); b.reg = 0 }
            let mut pidl = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(&b.path), None, &mut pidl, 0, None).is_ok() {
                let e = SHChangeNotifyEntry { pidl, fRecursive: BOOL(0) };
                let ev = SHCNE_CREATE | SHCNE_DELETE | SHCNE_MKDIR | SHCNE_RMDIR | SHCNE_RENAMEITEM | SHCNE_RENAMEFOLDER | SHCNE_UPDATEDIR;
                b.reg = SHChangeNotifyRegister(ctrl, SHCNRF_ShellLevel | SHCNRF_InterruptLevel, ev.0 as i32, M_FS + id as u32, 1, &e);
                CoTaskMemFree(Some(pidl as _));
            }
        }
    } }
    fn reload(&mut self, i: usize) {
        use std::os::windows::fs::MetadataExt;
        let loose: Vec<String> = if self.own_desktop() { self.cfg.loose.iter().map(|l| l.path.clone()).collect() } else { vec![] };
        if let Kind::Box(b) = &mut self.panels[i].kind {
            let mut dirs = vec![b.path.clone()];
            if b.path.eq_ignore_ascii_case(&known(&FOLDERID_Desktop)) { dirs.push(known(&FOLDERID_PublicDesktop)) }
            let mut v = vec![];
            for e in dirs.iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()) {
                let Ok(m) = e.metadata() else { continue };
                if m.file_attributes() & 6 != 0 { continue } // ocultos y de sistema
                let n = e.file_name().to_string_lossy().into_owned();
                let low = n.to_lowercase();
                let name = if low.ends_with(".lnk") || low.ends_with(".url") { n[..n.len() - 4].to_string() } else { n };
                v.push((m.is_dir(), m.last_write_time(), low, name, e.path().display().to_string()));
            }
            if b.list { v.sort_by(|a, b| b.1.cmp(&a.1)) } else { v.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.cmp(&b.2))) }
            v.retain(|x| !loose.contains(&x.4)); // los sueltos se ven en el fondo
            v.truncate(400);
            let mut old: HashMap<String, Item> = b.items.drain(..).map(|i| (i.path.clone(), i)).collect();
            b.items = v.into_iter().map(|(_, _, _, name, path)| old.remove(&path).unwrap_or(Item { name, path, icon: None, asked: false })).collect();
        }
        self.panels[i].hover = -1;
        self.paint(i);
    }
    fn hit(&self, i: usize, x: f32, y: f32) -> i32 {
        let p = &self.panels[i];
        let (x, y) = (x / self.zoom(i), y / self.zoom(i));
        match &p.kind {
            Kind::Loose(_) => 0,
            Kind::Weather if self.cfg.city.is_none() => 0,
            Kind::Calendar(_) if y < 40.0 => if x >= 252.0 { 2 } else if x >= 220.0 { 1 } else { -1 },
            Kind::Box(b) if y > HEAD && y < p.h - 8.0 => {
                let (cols, cw, ch) = cells(b.list, p.w, self.cfg.box_icon);
                let c = ((x - 10.0) / cw).floor();
                if c < 0.0 || c as usize >= cols { return -1 }
                let k = ((y - HEAD - 6.0 + b.scroll) / ch).floor() as i32 * cols as i32 + c as i32;
                if k >= 0 && (k as usize) < b.items.len() { k } else { -1 }
            }
            _ => -1,
        }
    }
    fn save(&mut self) {
        self.cfg.boxes.clear();
        for p in &self.panels {
            let kind = match &p.kind {
                Kind::Box(b) => { self.cfg.boxes.push(BoxCfg { x: p.x, y: p.y, w: p.w, h: b.full_h, list: b.list, folded: b.folded, title: b.title.clone(), path: b.path.clone() }); continue }
                Kind::Loose(_) => continue,
                Kind::Clock => "reloj", Kind::Calendar(_) => "calendario", Kind::System => "sistema", Kind::Weather => "clima",
            };
            if let Some(w) = self.cfg.widgets.iter_mut().find(|w| w.kind == kind) { w.x = p.x; w.y = p.y }
        }
        if let Some(d) = &self.dock { self.cfg.pins = d.items.iter().filter(|i| i.pinned).map(|i| i.path.clone()).collect() }
        self.stash();
        self.cfg.save();
    }
    fn remove_panel(&mut self, i: usize) { unsafe {
        let p = self.panels.remove(i);
        if let Kind::Box(b) = &p.kind { if b.reg != 0 { let _ = SHChangeNotifyDeregister(b.reg); } }
        let _ = DestroyWindow(p.hwnd);
    } }

    // ───────── Dock ─────────
    fn entry(&self, path: &str, pinned: bool) -> App1 {
        let n = shell::file_name(path);
        let name = match path { TRASH => "Papelera".to_string(), p if p.eq_ignore_ascii_case(r"C:\Windows\explorer.exe") => "Explorador".into(), p if p.starts_with("shell:") => shell::store_name(p).unwrap_or_else(|| n.into()), _ => n.rsplit_once('.').map(|x| x.0).unwrap_or(n).to_string() };
        let _ = self.jobs.send(Job { id: DOCK, path: path.into(), size: self.px(96.0), gen: 0 });
        App1 { path: path.into(), name, exe: shell::target(path), pinned, sep: false, icon: None, color: WHITE, wins: vec![], hop: 0.0 }
    }
    fn build_dock(&mut self) {
        let Ok(glass) = Glass::new(&self.comp, w!("BrumaVidrio"), true) else { return };
        glass.tint(self.accent);
        let Ok(hwnd) = self.window(DOCK, true) else { return };
        unsafe { DragAcceptFiles(hwnd, true) };
        let mut items: Vec<App1> = [(bar::START, "Inicio"), (bar::WINS, "Ventanas")].map(|(p, n)| App1 { path: p.into(), name: n.into(), exe: String::new(), pinned: false, sep: false, icon: None, color: WHITE, wins: vec![], hop: 0.0 }).into();
        items.extend(self.cfg.pins.clone().iter().map(|p| self.entry(p, true)));
        items.push(App1 { path: String::new(), name: String::new(), exe: String::new(), pinned: false, sep: true, icon: None, color: WHITE, wins: vec![], hop: 0.0 });
        items.push(self.entry(TRASH, false));
        self.dock = Some(Dock { hwnd, glass, items, w: 0.0, h: 0.0, mouse: 0.0, amp: 0.0, inside: false, vis: 0.0, show: true, full: false, down: None, hover: None, near: 0 });
        self.size_dock();
        self.start_anim();
    }
    fn icon_size(&self) -> f32 {
        let n = self.dock.as_ref().map_or(1, |d| d.items.len()) as f32;
        let avail = (self.work.right - self.work.left) as f32 / self.g.scale - 260.0;
        self.cfg.icon.min(avail / n - layout::GAP).max(20.0)
    }
    fn size_dock(&mut self) { unsafe {
        let base = self.icon_size();
        let (s, wk) = (self.g.scale, self.work);
        let Some(d) = &mut self.dock else { return };
        d.w = (d.items.len() as f32 * (base + layout::GAP) + 240.0).min((wk.right - wk.left) as f32 / s);
        d.h = base * self.cfg.zoom + 64.0;
        let (w, h) = ((d.w * s) as i32, (d.h * s) as i32);
        let (x, y) = ((wk.left + wk.right - w) / 2, wk.bottom - h);
        let _ = SetWindowPos(d.glass.hwnd, None, x - MARGIN, y - MARGIN, w + 2 * MARGIN, h + 2 * MARGIN, SWP_NOZORDER | SWP_NOACTIVATE);
    } }
    fn dock_layout(&self) -> (Vec<layout::Slot>, f32, f32) {
        let Some(d) = &self.dock else { return (vec![], 0.0, 0.0) };
        let b = self.icon_size();
        let seps: Vec<bool> = d.items.iter().map(|i| i.sep).collect();
        layout::dock(&seps, b, b * self.cfg.zoom, d.amp * d.amp * (3.0 - 2.0 * d.amp), d.mouse, d.w / 2.0)
    }
    fn paint_dock(&mut self) {
        let (slots, bx, bw) = self.dock_layout();
        let (base, s, wk, fg, ac) = (self.icon_size(), self.g.scale, self.work, self.fg, self.accent);
        let Some(d) = &mut self.dock else { return };
        let (w, h) = ((d.w * s) as i32, (d.h * s) as i32);
        let g = &mut self.g;
        if !g.begin(w, h) { return }
        let slide = (1.0 - d.vis) * 14.0;
        let (px, bh, rad) = (7.0, base + 18.0, g.rad * 0.85);
        let top = d.h - 6.0 - bh + slide;
        let bar = rc(bx - px, top, bw + 2.0 * px, bh);
        g.fill(bar, rad, WHITE, 0.012);
        g.rim(bar, rad);
        let floor = top + 7.0 + base;
        for (k, (it, sl)) in d.items.iter().zip(&slots).enumerate() {
            let c = sl.x + sl.w / 2.0;
            if it.sep { g.line(c, top + 14.0, c, top + bh - 14.0, 1.0, WHITE, 0.22); continue }
            let hop = (it.hop * std::f32::consts::PI).sin().abs() * 16.0 * it.hop.min(1.0);
            let pressed = d.down.is_some_and(|x| x.0 == k);
            let y = floor - sl.size - hop;
            if it.path == bar::START {
                let (q, l) = (sl.size * 0.31, c - sl.size * 0.36);
                for n in 0..4 { g.fill(rc(l + (n % 2) as f32 * (q + sl.size * 0.10), y + sl.size * 0.14 + (n / 2) as f32 * (q + sl.size * 0.10), q, q), q * 0.28, if n == 0 { WHITE } else { ac }, if pressed { 0.6 } else { 0.95 }) }
                continue;
            }
            if it.path == bar::WINS {
                // Dos ventanas, una detrás de la otra.
                let (z, a) = (sl.size, if pressed { 0.6 } else { 0.95 });
                g.fill(rc(c - z * 0.36, y + z * 0.16, z * 0.50, z * 0.40), z * 0.09, ac, a);
                g.fill(rc(c - z * 0.14, y + z * 0.42, z * 0.50, z * 0.40), z * 0.09, WHITE, a);
                continue;
            }
            match &it.icon {
                Some(im) => g.image(im, c - sl.size / 2.0, y, sl.size, if pressed { 0.65 } else { 1.0 }),
                None => { g.fill(rc(c - sl.size / 2.0, y, sl.size, sl.size), 11.0, WHITE, 0.14); g.text(&it.name.chars().take(1).collect::<String>(), rc(c - sl.size / 2.0, y, sl.size, sl.size), 18.0, 600, Al::C, WHITE, 0.9) }
            }
            // Trazo de luz: uno por ventana (máx. 3), con el color de la propia app.
            let n = it.wins.len().min(3);
            if n > 0 {
                let active = it.wins.contains(&fg);
                let (len, gap) = (if active { 16.0 } else { 7.0 } / n as f32 + if n > 1 { 2.0 } else { 0.0 }, 3.0);
                let tot = len * n as f32 + gap * (n as f32 - 1.0);
                for q in 0..n { g.fill(rc(c - tot / 2.0 + q as f32 * (len + gap), top + bh - 6.0, len, 2.5), 1.2, it.color, if active { 1.0 } else { 0.72 }) }
            }
        }
        if let (Some(k), true) = (d.hover, d.inside && d.down.is_none_or(|x| !x.2)) {
            if let (Some(it), Some(sl)) = (d.items.get(k), slots.get(k)) {
                if !it.sep {
                    let tw = g.text_width(&it.name, 13.0) + 26.0;
                    let r = rc((sl.x + sl.w / 2.0 - tw / 2.0).clamp(2.0, d.w - tw - 2.0), floor - sl.size - 38.0, tw, 27.0);
                    g.fill(r, 9.0, VEIL, 0.86 * d.amp);
                    g.text(&it.name, r, 13.0, 500, Al::C, WHITE, d.amp);
                }
            }
        }
        g.end(d.hwnd, (wk.left + wk.right - w) / 2, wk.bottom - h, d.vis);
        let m = MARGIN as f32;
        d.glass.panel(m + (bx - px) * s, m + top * s, (bw + 2.0 * px) * s, bh * s, rad * s);
        d.glass.opacity(d.vis);
    }
    fn start_anim(&mut self) { if !self.anim { self.anim = true; unsafe { SetTimer(Some(self.ctrl), 2, 15, None); } } }
    fn animate(&mut self) { unsafe {
        let Some(d) = &mut self.dock else { return };
        let step = |v: &mut f32, to: f32, k: f32| { *v = if *v < to { (*v + k).min(to) } else { (*v - k).max(to) }; *v != to };
        let was = d.vis;
        let mut busy = step(&mut d.amp, if d.inside && d.show { 1.0 } else { 0.0 }, 0.11);
        busy |= step(&mut d.vis, if d.show { 1.0 } else { 0.0 }, 0.10);
        for i in &mut d.items { if i.hop > 0.0 { i.hop = (i.hop - 0.05).max(0.0); busy |= i.hop > 0.0 } }
        let (a, b, vis) = (d.hwnd, d.glass.hwnd, d.vis);
        self.paint_dock();
        if was == 0.0 && vis > 0.0 {
            let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(b, Some(HWND_TOPMOST), 0, 0, 0, 0, f);
            let _ = SetWindowPos(a, Some(HWND_TOPMOST), 0, 0, 0, 0, f);
        }
        if vis == 0.0 { let _ = ShowWindow(a, SW_HIDE); let _ = ShowWindow(b, SW_HIDE); }
        if !busy { let _ = KillTimer(Some(self.ctrl), 2); self.anim = false }
    } }
    fn set_show(&mut self, show: bool) {
        let ctrl = self.ctrl;
        let Some(d) = &mut self.dock else { return };
        if d.show == show { return }
        d.show = show;
        d.near = 0;
        if !show { d.inside = false }
        // Solo mientras está oculto se consulta el cursor, para detectar el borde inferior.
        unsafe { if show && self.call.is_none() { let _ = KillTimer(Some(ctrl), 3); } else { SetTimer(Some(ctrl), 3, if self.call.is_some() { 40 } else { 120 }, None); } }
        self.start_anim();
    }
    fn covered(&self) -> (bool, bool) { unsafe {
        if DEMO { return (false, false) }
        let h = GetForegroundWindow();
        let mut r = RECT::default();
        // El menú Inicio y otros paneles de Windows ocupan toda la pantalla sin taparla de verdad.
        if h.is_invalid() || shell::is_desktop(h) || shell::class_of(h) == "Windows.UI.Core.CoreWindow" || !shell::is_app_window(h) || IsIconic(h).as_bool() || GetWindowRect(h, &mut r).is_err() { return (false, false) }
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let full = r.left <= 0 && r.top <= 0 && r.right >= sw && r.bottom >= sh && !IsZoomed(h).as_bool();
        let (_, _, bw) = self.dock_layout();
        let half = self.px(bw / 2.0);
        let c = (self.work.left + self.work.right) / 2;
        let over = r.bottom > self.work.bottom - self.px(self.icon_size() + 34.0) && r.top < self.work.bottom && r.left < c + half && r.right > c - half;
        (over || full, full)
    } }
    fn over_dock(&self) -> bool { unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let (_, _, w) = self.dock_layout();
        let c = (self.work.left + self.work.right) / 2;
        (p.x - c).abs() < self.px(w / 2.0 + 24.0) && p.y <= self.work.bottom + 2 && p.y > self.work.bottom - self.px(self.icon_size() * self.cfg.zoom + 34.0)
    } }
    fn poll_edge(&mut self) { unsafe {
        if self.call_poll() { return }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let (_, _, w) = self.dock_layout();
        let half = self.px(w / 2.0);
        let (c, b) = ((self.work.left + self.work.right) / 2, self.work.bottom);
        let edge = p.y >= b - 8 && p.y <= b + 2 && (p.x - c).abs() < half;
        let Some(d) = &mut self.dock else { return };
        if edge && !d.full && GetAsyncKeyState(VK_LBUTTON.0 as i32) >= 0 { d.near += 1 } else { d.near = 0 }
        if d.near >= 2 { d.inside = true; d.mouse = d.w / 2.0 + (p.x - c) as f32 / self.g.scale; self.set_show(true) }
    } }
    fn activate(&mut self, k: usize) { unsafe {
        let fg = self.fg;
        let Some(it) = self.dock.as_mut().and_then(|d| d.items.get_mut(k)) else { return };
        if it.path == bar::START { bar::press(&[VK_LWIN]); return }
        if it.path == bar::WINS { self.toggle_over(); return }
        if it.wins.is_empty() {
            it.hop = 2.0;
            shell::open(&it.path);
        } else {
            let at = it.wins.iter().position(|&w| w == fg);
            let h = HWND(it.wins[at.map_or(0, |i| (i + 1) % it.wins.len())] as _);
            if at.is_some() && it.wins.len() == 1 { let _ = ShowWindowAsync(h, SW_MINIMIZE); }
            else { if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); } let _ = SetForegroundWindow(h); }
        }
        self.start_anim();
    } }
    /// Relaciona ventanas abiertas con iconos. Devuelve true si cambió algo.
    fn scan(&mut self) -> bool {
        if DEMO { if let Some(d) = &mut self.dock { for k in [2, 5, 7] { if let Some(i) = d.items.get_mut(k) { i.wins = vec![1] } } } return false }
        let wins: Vec<HWND> = shell::top_windows().into_iter().filter(|&h| shell::is_app_window(h)).collect();
        let live: Vec<isize> = wins.iter().map(|h| h.0 as isize).collect();
        self.names.retain(|k, _| live.contains(k));
        let mut open: Vec<(isize, String)> = vec![];
        for h in &wins { let id = h.0 as isize; if let Some(n) = self.names.entry(id).or_insert_with(|| shell::app_of(*h)) { open.push((id, n.clone())) } }
        open.sort();
        let Some(d) = &mut self.dock else { return false };
        let before: Vec<(String, Vec<isize>)> = d.items.iter().map(|i| (i.path.clone(), i.wins.clone())).collect();
        let mut left = open;
        for pinned in [true, false] {
            for it in d.items.iter_mut().filter(|i| i.pinned == pinned && !i.sep) {
                let mut mine = vec![];
                left.retain(|(h, n)| { let m = shell::same_app(&it.exe, &n.to_lowercase()); if m { mine.push(*h) } !m });
                it.wins = mine;
            }
        }
        d.items.retain(|i| i.pinned || i.sep || i.path == TRASH || i.path.starts_with("bruma:") || !i.wins.is_empty());
        let mut new: Vec<(String, Vec<isize>)> = vec![];
        for (h, n) in left { match new.iter_mut().find(|x| x.0 == n) { Some(x) => x.1.push(h), None => new.push((n, vec![h])) } }
        for (n, w) in new {
            let mut e = self.entry(&n, false);
            e.wins = w;
            let d = self.dock.as_mut().unwrap();
            let at = d.items.len() - 1;
            d.items.insert(at, e);
        }
        let d = self.dock.as_mut().unwrap();
        let after: Vec<(String, Vec<isize>)> = d.items.iter().map(|i| (i.path.clone(), i.wins.clone())).collect();
        if after.len() != before.len() { d.down = None; d.hover = None; self.size_dock() }
        after != before
    }

    // ───────── Ciclo ─────────
    fn tick(&mut self) { unsafe {
        if self.finder.is_some() || self.center.is_some() || self.over.is_some() || self.spaces.is_some() { return } // el buscador tiene el foco: el dock conserva su estado
        self.fg = GetForegroundWindow().0 as isize;
        let (over, full) = self.covered();
        let called = !DEMO && self.called(full);
        let full = full && !called;
        if let Some(d) = &mut self.dock { d.full = full }
        // Si apareció por el borde y el cursor nunca pasó por encima, no llega el aviso de salida: se comprueba aquí.
        if self.dock.as_ref().is_some_and(|d| d.inside && d.down.is_none()) && !self.over_dock() {
            if let Some(d) = &mut self.dock { d.inside = false; d.hover = None }
            self.start_anim();
        }
        let fixed = self.cfg.dock_fixed;
        let inside = self.dock.as_ref().is_some_and(|d| d.inside);
        self.set_show(!full && (fixed || !over || inside || called || self.settings.is_some()));
        self.show_bar(!full);
        if self.watch_taskbar() { self.set_show(false) }
        if full { return } // En juegos o video a pantalla completa no se dibuja nada.
        if !DEMO { self.lift(); self.sync_icons() }
        self.keep_level();
        let changed = self.scan();
        if (changed || self.ticks == 0) && !self.anim { self.paint_dock() }
        self.active_name();
        if !DEMO { self.explorer(self.cfg.explorer_alpha) }
    } }
    fn second(&mut self) { unsafe {
        self.ticks += 1;
        let old = self.fg;
        if self.view.as_mut().is_some_and(|v| !matches!(v.try_wait(), Ok(None))) { self.view = None }
        self.sky_second();
        self.cover_second();
        self.tick();
        if self.dock.as_ref().is_some_and(|d| d.full) { return }
        if old != self.fg && !self.anim { self.paint_dock() }
        let t = GetLocalTime();
        if t.wMinute != self.minute {
            self.minute = t.wMinute;
            self.paint_bar();
            for i in 0..self.panels.len() { if matches!(self.panels[i].kind, Kind::Clock | Kind::Calendar(_)) { self.paint(i) } }
        }
        if self.ticks % 2 == 0 {
            let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
            let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
            let v = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
            let (idle, all) = (v(i), v(k) + v(u));
            let (di, da) = (idle.saturating_sub(self.times.0), all.saturating_sub(self.times.1));
            if da > 0 && self.times.1 > 0 { self.cpu = (1.0 - di as f32 / da as f32).clamp(0.0, 1.0) }
            self.times = (idle, all);
            for i in 0..self.panels.len() { if matches!(self.panels[i].kind, Kind::System) { self.paint(i) } }
        }
    } }
    /// Con "Mostrar escritorio" (Win+D) el escritorio sube por encima de todo; los paneles suben con él y luego vuelven al fondo.
    fn keep_level(&mut self) { unsafe {
        let Some(first) = self.panels.first() else { return };
        let fg = HWND(self.fg as _);
        // Al elegir un archivo o mirar su vista rápida, los paneles se quedan donde están.
        if fg == self.ctrl || shell::class_of(fg) == "BrumaVista" { return }
        // Con los ajustes abiertos, los paneles suben para que se vean los cambios.
        let want = if DEMO || self.settings.is_some() { true } else if shell::is_desktop(fg) {
            self.raised || { let mut h = GetWindow(fg, GW_HWNDNEXT); let mut below = false; while let Ok(x) = h { if x == first.hwnd { below = true; break } h = GetWindow(x, GW_HWNDNEXT) } below }
        } else { false };
        if want == self.raised { return }
        self.raised = want;
        let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        for p in &self.panels {
            if want {
                if let Some(g) = &p.glass { let _ = SetWindowPos(g.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, f); }
            } else {
                for h in [Some(p.hwnd), p.glass.as_ref().map(|g| g.hwnd)].into_iter().flatten() { let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, f); let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, f); }
            }
        }
        if want {
            for p in &self.panels { let _ = SetWindowPos(p.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, f); }
            if let Some(s) = &self.settings { s.front() }
        } else { self.sink() }
    } }
    fn icons_ready(&mut self) {
        let done = std::mem::take(&mut *DONE.lock().unwrap());
        let mut touched = vec![];
        for d in done {
            if d.id == wave::COVER { self.cover_ready(&d.px); if !touched.contains(&d.id) { touched.push(d.id) } continue }
            let bmp = self.g.bitmap(&d.px.px, d.px.w, d.px.h);
            if d.id == DOCK {
                let color = shell::vivid(&d.px.px).unwrap_or(WHITE);
                if let Some(k) = &mut self.dock { for i in k.items.iter_mut().filter(|i| i.path == d.path) { i.icon = bmp.clone(); i.color = color } }
            } else if d.id == finder::SEARCH { self.search_icon(&d.path, bmp)
            } else if let Some(p) = self.panels.iter_mut().find(|p| p.id == d.id) {
                match &mut p.kind { Kind::Box(b) => for i in b.items.iter_mut().filter(|i| i.path == d.path) { i.icon = bmp.clone() }, Kind::Loose(i) => i.icon = bmp.clone(), _ => {} }
            }
            if !touched.contains(&d.id) { touched.push(d.id) }
        }
        for id in touched { if id == DOCK { if !self.anim { self.paint_dock() } } else if id == wave::COVER { self.paint_center(); self.paint_mini() } else if id == finder::SEARCH { self.paint_search() } else if let Some(i) = self.index(id) { self.paint(i) } }
    }
    fn relayout(&mut self) {
        self.work = work_area();
        for i in 0..self.panels.len() { self.place(i); self.paint(i) }
        self.size_dock();
        self.paint_dock();
        self.paint_bar();
    }
    fn recolor(&mut self, force: bool) {
        let Some(c) = shell::desktop_color() else { return };
        // Con un fondo animado el color varía un poco en cada lectura: solo se cambia si es otro color de verdad.
        if !force && c.iter().zip(self.base).all(|(a, b)| (a - b).abs() < 0.12) { return }
        self.base = c;
        self.skin();
        self.repaint();
    }
    /// Aplica el tema elegido (sin redibujar).
    fn skin(&mut self) {
        let t = theme::get(&self.cfg.theme);
        self.accent = t.accent.unwrap_or(self.base);
        self.g.skin(t);
        self.retint();
    }
    fn repaint(&mut self) {
        self.paint_settings();
        self.paint_bar();
        self.paint_dock();
        // Se vuelve a colocar cada panel porque el redondeo cambia con el tema.
        for i in 0..self.panels.len() { self.place(i); self.paint(i) }
    }
    fn set_theme(&mut self, id: &str) { self.cfg.theme = id.into(); self.skin(); self.repaint(); self.save() }
    fn tray(&self, op: NOTIFY_ICON_MESSAGE) { unsafe {
        let mut n = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.ctrl, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: M_TRAY, ..Default::default() };
        for (a, b) in n.szTip.iter_mut().zip("Bruma\0".encode_utf16()) { *a = b }
        let ic = if op == NIM_ADD { tray_icon(self.accent) } else { None };
        n.hIcon = ic.unwrap_or_default();
        let _ = Shell_NotifyIconW(op, &n);
        if let Some(i) = ic { let _ = DestroyIcon(i); }
    } }
}
fn widget_h(k: &Kind) -> f32 { match k { Kind::Clock => 130.0, Kind::Calendar(_) => 270.0, Kind::Weather => 200.0, _ => 140.0 } }
fn cells(list: bool, w: f32, ic: f32) -> (usize, f32, f32) {
    let u = w - 20.0;
    if list { (1, u, (10.0 + ic * 20.0 / 46.0).max(24.0)) } else { let c = (u / (ic + 44.0)).floor().max(1.0); (c as usize, u / c, ic + 40.0) }
}
fn scroll_max(b: &BoxData, w: f32, h: f32, ic: f32) -> f32 {
    let (c, _, ch) = cells(b.list, w, ic);
    (b.items.len().div_ceil(c) as f32 * ch + 12.0 - (h - HEAD - 8.0)).max(0.0)
}
fn tray_icon(c: Rgb) -> Option<HICON> { unsafe {
    let n = 32i32;
    let mut px = vec![0u8; (n * n * 4) as usize];
    for y in 0..n { for x in 0..n {
        let bar = [(5, 14), (13, 4), (21, 9)].iter().any(|&(l, t)| x >= l && x < l + 5 && y >= t && y < 28);
        if bar { let k = 1.0 - (y as f32 / 32.0) * 0.45; let o = ((y * n + x) * 4) as usize; for (q, v) in [c[2], c[1], c[0]].iter().enumerate() { px[o + q] = ((v * 0.6 + 0.4) * k * 255.0) as u8 } px[o + 3] = 255 }
    } }
    let col = CreateBitmap(n, n, 1, 32, Some(px.as_ptr() as _));
    let mask = CreateBitmap(n, n, 1, 1, Some(vec![0u8; 128].as_ptr() as _));
    let r = CreateIconIndirect(&ICONINFO { fIcon: BOOL(1), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: col }).ok();
    let _ = DeleteObject(col.into()); let _ = DeleteObject(mask.into());
    r
} }

// ───────── Menú ─────────
fn autostart() -> bool { unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Bruma"), RRF_RT_REG_SZ, None, None, None).is_ok() } }
unsafe fn set_autostart(on: bool) {
    if !on { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Bruma")); }
    else if let Ok(e) = std::env::current_exe() {
        let u: Vec<u16> = format!("\"{}\"\0", e.display()).encode_utf16().collect();
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Bruma"), REG_SZ.0, Some(u.as_ptr() as _), (u.len() * 2) as u32);
    }
}
/// Primera apertura: pregunta una sola vez por el inicio con Windows y agrega Bruma al menú Inicio.
unsafe fn welcome() {
    let Ok(exe) = std::env::current_exe() else { return };
    // Abierto desde dentro del .zip: la carpeta temporal desaparece, así que se pregunta la próxima vez.
    if exe.starts_with(std::env::temp_dir()) { return }
    let lnk = known(&FOLDERID_Programs) + r"\BrumaDesk.lnk";
    if autostart() {
        // Ya lo había activado antes de esta versión.
        if !std::path::Path::new(&lnk).exists() { let _ = shell::make_link(&lnk, &exe); }
    } else {
        let _ = shell::make_link(&lnk, &exe);
        let r = MessageBoxW(None, w!("¿Quieres que Bruma se abra sola al iniciar Windows?\n\nPuedes cambiarlo cuando quieras: clic derecho en cualquier panel → Iniciar con Windows.\n\nTambién la encuentras en el menú Inicio como BrumaDesk."), w!("BrumaDesk"), MB_YESNO | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND);
        // Si Bruma se cerró con la pregunta abierta, no cuenta como respuesta.
        if r != IDYES && r != IDNO { return }
        if r == IDYES { set_autostart(true) }
    }
    if let Some(a) = app() { a.cfg.greeted = true; a.save() }
}
unsafe fn menu(id: isize, hit: i32) {
    let Some(a) = app() else { return };
    let ctrl = a.ctrl;
    let Ok(m) = CreatePopupMenu() else { return };
    let add = |m: HMENU, n: usize, t: &str, on: bool| { let _ = AppendMenuW(m, MF_STRING | if on { MF_CHECKED } else { MF_UNCHECKED }, n, &HSTRING::from(t)); };
    let sep = |m: HMENU| { let _ = AppendMenuW(m, MF_SEPARATOR, 0, None); };
    let (mut path, mut exe, mut wins) = (String::new(), String::new(), vec![]);
    // Sobre una app el menú habla de la app; lo de Bruma pasa a un submenú.
    let mut own = m;
    let start = id == DOCK && a.dock.as_ref().and_then(|d| d.items.get(hit as usize)).is_some_and(|i| i.path == bar::START);
    
    let system = |m: HMENU| for (n, t) in system::entries() { if t == "-" { sep(m) } else { add(m, n, t, false) } };
    if start { system(m); sep(m); own = CreatePopupMenu().unwrap_or_default(); let _ = AppendMenuW(m, MF_POPUP, own.0 as usize, w!("Bruma")); }
    if id == DOCK {
        if let Some(i) = a.dock.as_ref().and_then(|d| d.items.get(hit as usize)).filter(|i| !i.sep && !i.path.starts_with("bruma:")) {
            path = i.path.clone();
            add(m, 1, if i.wins.is_empty() { "Abrir" } else { "Abrir otra ventana" }, false);
            if i.pinned { add(m, 2, "Quitar del dock", false) } else if path != TRASH { add(m, 3, "Mantener en el dock", false) }
            (exe, wins) = (i.exe.clone(), i.wins.clone());
            let alive = !system::processes(&exe).is_empty();
            if !wins.is_empty() || alive { sep(m) }
            if !wins.is_empty() { add(m, 4, &if wins.len() == 1 { "Cerrar".to_string() } else { format!("Cerrar las {} ventanas", wins.len()) }, false) }
            if alive { add(m, 5, "Finalizar tarea (sin guardar)", false) }
            sep(m);
            add(m, system::FIRST, "Administrador de tareas", false);
            own = CreatePopupMenu().unwrap_or_default();
            let _ = AppendMenuW(m, MF_POPUP, own.0 as usize, w!("Bruma"));
        }
    } else if let Some(i) = a.index(id) {
        if matches!(a.panels[i].kind, Kind::Weather) { add(m, 16, "Cambiar ciudad…", false); sep(m) }
        if let Kind::Loose(t) = &a.panels[i].kind {
            path = t.path.clone();
            add(m, 1, "Abrir", false); add(m, 17, "Vista rápida\tEspacio", false); add(m, 10, "Mostrar en su carpeta", false); add(m, 15, "Devolver a la caja Escritorio", false);
            sep(m);
        }
        if let Kind::Box(b) = &a.panels[i].kind {
            if let Some(it) = b.items.get(hit.max(-1) as usize) {
                path = it.path.clone();
                add(m, 1, "Abrir", false); add(m, 17, "Vista rápida\tEspacio", false); add(m, 10, "Mostrar en su carpeta", false);
            } else {
                add(m, 11, "Abrir carpeta", false); add(m, 12, "Ver como lista", b.list); add(m, 13, "Plegar", b.folded); add(m, 14, "Quitar caja (no borra archivos)", false);
            }
            sep(m);
        }
    }
    let root = m;
    let m = own;
    let key = finder::KEYS[a.cfg.hotkey as usize % 3].0;
    add(m, 22, &format!("Buscar…\t{}", if a.key_ok { key } else { "atajo ocupado" }), false);
    add(m, 24, "Ver ventanas abiertas\tCtrl+Alt+V", false);
    sep(m);
    add(m, 23, "Ajustes de Bruma…", false);
    add(m, 20, "Nueva caja desde carpeta…", false);
    add(m, 21, "Agregar app al dock…", false);
    sep(m);
    let sp = CreatePopupMenu().unwrap_or_default();
    for (k, s) in a.cfg.spaces.iter().enumerate() { add(sp, 80 + k, &s.name, k == a.cfg.space) }
    sep(sp);
    if a.cfg.spaces.len() < spaces::MAX { add(sp, 90, "Agregar espacio", false) }
    add(sp, 91, "Personalizar este espacio…", false);
    let _ = AppendMenuW(m, MF_POPUP, sp.0 as usize, w!("Espacios de trabajo"));
    let te = CreatePopupMenu().unwrap_or_default();
    for (k, t) in theme::THEMES.iter().enumerate() { add(te, 100 + k, t.name, a.cfg.theme == t.id) }
    let _ = AppendMenuW(m, MF_POPUP, te.0 as usize, w!("Tema"));
    let sub = CreatePopupMenu().unwrap_or_default();
    for (k, w) in a.cfg.widgets.iter().enumerate() { add(sub, 30 + k, match w.kind.as_str() { "reloj" => "Reloj", "calendario" => "Calendario", "clima" => "Clima (usa internet)", _ => "Sistema" }, w.on) }
    let _ = AppendMenuW(m, MF_POPUP, sub.0 as usize, w!("Widgets"));
    let ex = CreatePopupMenu().unwrap_or_default();
    let levels = [(255u8, "Apagada"), (230, "Suave (10 %)"), (209, "Media (18 %)"), (189, "Alta (26 %)"), (168, "Muy alta (34 %)")];
    for (k, (v, t)) in levels.iter().enumerate() { add(ex, 40 + k, t, a.cfg.explorer_alpha == *v) }
    let _ = AppendMenuW(m, MF_POPUP, ex.0 as usize, w!("Transparencia de las carpetas abiertas"));
    let ks = CreatePopupMenu().unwrap_or_default();
    for (k, v) in finder::KEYS.iter().enumerate() { add(ks, 70 + k, v.0, a.cfg.hotkey as usize == k) }
    let _ = AppendMenuW(m, MF_POPUP, ks.0 as usize, w!("Atajo del buscador"));
    add(m, 53, "Reemplazar la barra de tareas", a.cfg.bar);
    add(m, 50, "Dock siempre visible", a.cfg.dock_fixed);
    add(m, 51, "Actualizar color del fondo", false);
    let auto = autostart();
    add(m, 52, "Iniciar con Windows", auto);
    if root == own {
        sep(m);
        add(m, system::FIRST, "Administrador de tareas", false);
        let sy = CreatePopupMenu().unwrap_or_default();
        system(sy);
        let _ = AppendMenuW(m, MF_POPUP, sy.0 as usize, w!("Sistema"));
    }
    sep(m);
    add(m, 60, "Salir de Bruma", false);
    let m = root;
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let _ = SetForegroundWindow(ctrl);
    let c = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, ctrl, None).0 as usize;
    let _ = DestroyMenu(m);
    if system::is(c) { system::run(c); return }
    // El menú procesa mensajes: se vuelve a pedir el estado.
    let Some(a) = app() else { return };
    let pi = a.index(id);
    match c {
        1 => shell::open(&path),
        2 | 3 => {
            if let Some(d) = &mut a.dock {
                if let Some(k) = d.items.iter().position(|i| i.path == path) {
                    let mut it = d.items.remove(k);
                    it.pinned = c == 3;
                    let s = d.items.iter().position(|i| i.sep).unwrap_or(0);
                    if c == 3 { d.items.insert(s, it) } else if !it.wins.is_empty() { let e = d.items.len() - 1; d.items.insert(e, it) }
                }
            }
            a.size_dock(); a.paint_dock(); a.save();
        }
        4 => for w in wins { let _ = PostMessageW(Some(HWND(w as _)), WM_CLOSE, WPARAM(0), LPARAM(0)); },
        5 => system::kill(&exe),
        15 => a.unloose(&path),
        10 => shell::reveal(&path),
        11..=14 => if let Some(i) = pi {
            if c == 14 { a.remove_panel(i); a.redeal() } else if let Kind::Box(b) = &mut a.panels[i].kind {
                match c { 11 => shell::open(&b.path), 12 => { b.list = !b.list; b.scroll = 0.0; a.reload(i) } _ => fold(a, i) }
            }
            a.save();
        },
        16 => a.open_city(),
        17 => { a.choose(id, hit.max(0) as usize); a.quick_look() }
        24 => a.toggle_over(),
        80..=88 => a.go_space(c - 80),
        90 => a.new_space(),
        91 => a.edit_space(false),
        100..=104 => a.set_theme(theme::THEMES[c - 100].id),
        20 | 21 => if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).arg(if c == 20 { "--elegir-carpeta" } else { "--elegir-app" }).spawn(); },
        30..=39 if a.cfg.city.is_none() && a.cfg.widgets.get(c - 30).is_some_and(|w| w.kind == "clima" && !w.on) => a.open_city(),
        30..=39 => if let Some(w) = a.cfg.widgets.get_mut(c - 30) {
            w.on = !w.on;
            let w = w.clone();
            if w.on { a.add_widget(&w) } else if let Some(i) = a.panels.iter().position(|p| matches!((&p.kind, w.kind.as_str()), (Kind::Clock, "reloj") | (Kind::Calendar(_), "calendario") | (Kind::System, "sistema") | (Kind::Weather, "clima"))) { a.remove_panel(i) }
            a.save();
        },
        40..=44 => { a.cfg.explorer_alpha = levels[c - 40].0; a.explorer(a.cfg.explorer_alpha); a.save() }
        50 => { a.cfg.dock_fixed = !a.cfg.dock_fixed; a.tick(); a.save() }
        22 => a.toggle_search(),
        23 => a.open_settings(),
        70..=72 => { a.cfg.hotkey = (c - 70) as u8; a.hotkey(); a.save() }
        53 => { a.cfg.bar = !a.cfg.bar; if a.cfg.bar { a.bar_on() } else { a.bar_off() } a.save(); SetTimer(Some(ctrl), 5, 500, None); }
        51 => a.recolor(true),
        52 => set_autostart(!auto),
        60 => { let _ = PostMessageW(Some(ctrl), WM_CLOSE, WPARAM(0), LPARAM(0)); }
        _ => {}
    }
}
fn fold(a: &mut App, i: usize) {
    let p = &mut a.panels[i];
    if let Kind::Box(b) = &mut p.kind { b.folded = !b.folded; p.h = if b.folded { HEAD } else { b.full_h } }
    a.place(i);
    a.paint(i);
}
fn add_pin(a: &mut App, path: &str) {
    if a.dock.as_ref().is_none_or(|d| d.items.iter().any(|i| i.pinned && i.path.eq_ignore_ascii_case(path))) { return }
    let e = a.entry(path, true);
    if let Some(d) = &mut a.dock { let s = d.items.iter().position(|i| i.sep).unwrap_or(0); d.items.insert(s, e) }
    a.scan();
    a.size_dock(); a.paint_dock(); a.save();
}

// ───────── Ventanas ─────────
unsafe extern "system" fn plain_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }
unsafe extern "system" fn ctrl_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(a) = app() else { return DefWindowProcW(h, m, w, l) };
    match m {
        WM_TIMER => match w.0 {
            1 => a.second(),
            2 => a.animate(),
            3 => a.poll_edge(),
            4 => { let _ = KillTimer(Some(h), 4); for id in std::mem::take(&mut a.dirty) { if let Some(i) = a.index(id) { a.reload(i) } } a.loose_sync() }
            6 => a.wave_tick(),
            7 => { let _ = KillTimer(Some(h), 7); a.ask_city() }
            8 => a.over_frame(),
            5 => { let _ = KillTimer(Some(h), 5); a.relayout(); a.recolor(false) }
            _ => {}
        },
        M_TICK => { a.tick(); if !a.anim { a.paint_dock() } }
        M_ICON => a.icons_ready(),
        WM_HOTKEY => if w.0 == 2 { a.toggle_over() } else { a.toggle_search() },
        M_SKY => a.sky_ready(),
        M_PICK => if let Some(&(id, k)) = a.shown.get(w.0) { a.select(id, k) },
        WM_KEYDOWN => a.pick_key(VIRTUAL_KEY(w.0 as u16), l.0 & (1 << 30) != 0),
        WM_ACTIVATE => { if w.0 & 0xffff == 0 && a.view.is_none() { a.unpick() } return DefWindowProcW(h, m, w, l) }
        M_FOUND => a.found(),
        M_INDEX => a.requery(),
        M_CLOSE => if a.finder.as_ref().is_some_and(|f| f.hwnd.0 as usize == w.0) { a.close_search(false) } else if a.center.as_ref().is_some_and(|c| c.hwnd.0 as usize == w.0) { a.close_center() }
            else if a.over.as_ref().is_some_and(|o| o.hwnd.0 as usize == w.0) { a.close_over(false) } else if a.spaces.as_ref().is_some_and(|o| o.hwnd.0 as usize == w.0) { a.close_spaces() },
        M_STATUS => if !DEMO { a.status_ready() },
        #[cfg(feature = "demo")]
        _ if (WM_APP + 20..WM_APP + 36).contains(&m) => demo::act(a, m - WM_APP - 20, w.0, l.0),
        M_MOVE => a.follow(),
        M_DRAG => desk::drag(w.0 as isize, l.0 as usize),
        M_HELLO => welcome(),
        M_MENU => menu(w.0 as isize, l.0 as i32),
        M_TRAY => if matches!(l.0 as u32, WM_RBUTTONUP | WM_LBUTTONUP) { menu(0, -1) },
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => { SetTimer(Some(h), 5, 700, None); }
        WM_COPYDATA => {
            let c = &*(l.0 as *const COPYDATASTRUCT);
            if c.lpData.is_null() || c.cbData > 65536 { return LRESULT(0) }
            let p = String::from_utf16_lossy(std::slice::from_raw_parts(c.lpData as *const u16, c.cbData as usize / 2));
            if c.dwData == 1 && std::path::Path::new(&p).is_dir() {
                let n = a.panels.len() as f32 * 14.0;
                a.add_box(&BoxCfg { x: 200.0 + n, y: 60.0 + n, w: 300.0, h: 290.0, list: false, folded: false, title: shell::file_name(&p).into(), path: p });
                a.redeal();
                a.save();
            } else if c.dwData == 2 { add_pin(a, &p) }
            if std::mem::take(&mut a.editing) { a.edit_space(false) }
            return LRESULT(1);
        }
        WM_CLOSE => {
            if DEMO { let _ = TerminateProcess(GetCurrentProcess(), 0); }
            a.close_search(false);
            a.close_over(false);
            a.close_spaces();
            a.close_settings();
            if let Some(mut v) = a.view.take() { let _ = v.kill(); }
            a.bar_off();
            bar::desktop_icons(false);
            a.explorer(255);
            a.stop_guard();
            a.save();
            a.tray(NIM_DELETE);
            while !a.panels.is_empty() { a.remove_panel(0) }
            if let Some(d) = a.dock.take() { let _ = DestroyWindow(d.hwnd); }
            // Todo quedó guardado y restaurado. WM_QUIT podía perderse en un bucle de mensajes anidado y dejar el proceso vivo.
            let _ = TerminateProcess(GetCurrentProcess(), 0);
        }
        WM_ENDSESSION if w.0 != 0 => { a.bar_off(); bar::desktop_icons(false); a.save(); a.stop_guard() }
        _ if m >= M_FS && m < M_FS + 0x2000 => { let id = (m - M_FS) as isize; if !a.dirty.contains(&id) { a.dirty.push(id) } SetTimer(Some(h), 4, 350, None); }
        _ if m == a.taskbar_msg && m != 0 => { a.tray(NIM_ADD); a.raised = false; if a.bar.is_some() { a.bar_off(); a.bar_on() } a.relayout() }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

/// Muestra una ventana y le da el foco (la demo nunca lo quita al usuario).
unsafe fn activate_window(h: HWND) {
    let _ = ShowWindow(h, if DEMO { SW_SHOWNOACTIVATE } else { SW_SHOW });
    if !DEMO { let _ = SetForegroundWindow(h); }
}
/// Captura el mouse durante un arrastre (en la demo mandaría el cursor real).
unsafe fn grab(h: HWND) { if !DEMO { SetCapture(h); } }
unsafe fn track(h: HWND) {
    if DEMO { return }
    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
    let _ = TrackMouseEvent(&mut t);
}
unsafe extern "system" fn panel_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if DEMO && m == WM_NCHITTEST { return LRESULT(HTTRANSPARENT as isize) } // la demo solo atiende al grabador
    let id = GetWindowLongPtrW(h, GWLP_USERDATA);
    let Some(a) = app() else { return DefWindowProcW(h, m, w, l) };
    if id == finder::SEARCH { return finder::proc(a, h, m, w, l, ((l.0 >> 16) & 0xffff) as i16 as f32 / a.g.scale) }
    if id == bar::CENTER { if m == WM_MOUSEMOVE { track(h) } return bar::center_proc(a, h, m, w, l, (l.0 & 0xffff) as i16 as f32 / a.g.scale, ((l.0 >> 16) & 0xffff) as i16 as f32 / a.g.scale) }
    if id == settings::SETTINGS { if m == WM_MOUSEMOVE { track(h) } return settings::settings_proc(a, h, m, w, l, (l.0 & 0xffff) as i16 as f32 / a.g.scale, ((l.0 >> 16) & 0xffff) as i16 as f32 / a.g.scale) }
    let s = a.g.scale;
    let (x, y) = ((l.0 & 0xffff) as i16 as f32 / s, ((l.0 >> 16) & 0xffff) as i16 as f32 / s);
    if m == WM_MOUSEMOVE { track(h) }
    if id == over::OVER { return over::over_proc(a, h, m, w, l, x, y) }
    if id == spaces::SPACES { return spaces::spaces_proc(a, h, m, w, l, x, y) }
    if m == WM_MOUSEACTIVATE { return LRESULT(MA_NOACTIVATE as isize) }
    if id == bar::BAR { return bar::bar_proc(a, h, m, w, l, x) }
    if id == DOCK { return dock_proc(a, h, m, w, l, x) }
    let Some(i) = a.index(id) else { return DefWindowProcW(h, m, w, l) };
    match m {
        WM_MOUSEMOVE => {
            if let Some((resize, ox, oy)) = a.panels[i].drag {
                let mut c = POINT::default();
                let _ = GetCursorPos(&mut c);
                let (cx, cy) = (c.x as f32 / s, c.y as f32 / s);
                let p = &mut a.panels[i];
                let old = (p.x, p.y, p.w, p.h);
                if resize { p.w = (cx - p.x + ox).max(200.0); p.h = (cy - p.y + oy).max(130.0); if let Kind::Box(b) = &mut p.kind { b.full_h = p.h } }
                else { p.x = cx - ox; p.y = cy - oy }
                if old != (p.x, p.y, p.w, p.h) { a.place(i); if resize { a.paint(i) } }
            } else if let Some((_, k, px, py)) = a.press.filter(|q| q.0 == id && w.0 & 1 != 0) {
                if (x - px).hypot(y - py) > 6.0 { a.press = None; let _ = PostMessageW(Some(a.ctrl), M_DRAG, WPARAM(id as usize), LPARAM(k as isize)); }
            } else {
                let k = a.hit(i, x, y);
                if k != a.panels[i].hover { a.panels[i].hover = k; a.paint(i) }
                let p = &a.panels[i];
                if matches!(&p.kind, Kind::Box(b) if !b.folded) && x > p.w - 18.0 && y > p.h - 18.0 { SetCursor(LoadCursorW(None, IDC_SIZENWSE).ok()); }
            }
        }
        WM_MOUSELEAVE => if a.panels[i].hover != -1 { a.panels[i].hover = -1; a.paint(i) },
        WM_LBUTTONDOWN => {
            let k = a.hit(i, x, y);
            if k >= 0 && matches!(a.panels[i].kind, Kind::Weather) { a.open_city(); return LRESULT(0) }
            if k < 0 { a.unpick() }
            let p = &mut a.panels[i];
            if k >= 0 {
                if matches!(p.kind, Kind::Box(_) | Kind::Loose(_)) { a.press = Some((id, k, x, y)) }
                if let Kind::Calendar(o) = &mut p.kind { *o += if k == 1 { -1 } else { 1 }; a.paint(i) }
            } else {
                let resize = matches!(&p.kind, Kind::Box(b) if !b.folded) && x > p.w - 18.0 && y > p.h - 18.0;
                p.drag = Some(if resize { (true, p.w - x, p.h - y) } else { (false, x, y) });
                SetCapture(h);
            }
        }
        WM_LBUTTONUP => {
            if let Some((_, k, ..)) = a.press.take().filter(|p| p.0 == id) { a.choose(id, k as usize); return LRESULT(0) }
            if let Some((resize, ..)) = a.panels[i].drag.take() {
                let _ = ReleaseCapture();
                // Se mueve libre y al soltar se alinea a la cuadrícula.
                let snap = |v: f32| (v / 10.0).round() * 10.0;
                let p = &mut a.panels[i];
                if resize { p.w = snap(p.w); p.h = snap(p.h); if let Kind::Box(b) = &mut p.kind { b.full_h = p.h } } else { p.x = snap(p.x); p.y = snap(p.y) }
                a.place(i);
                a.paint(i);
                a.save();
            }
        }
        WM_CAPTURECHANGED => a.panels[i].drag = None,
        WM_LBUTTONDBLCLK => {
            let k = a.hit(i, x, y);
            match &mut a.panels[i].kind {
                Kind::Box(b) => if let Some(it) = b.items.get(k.max(-1) as usize) { shell::open(&it.path) } else if y < HEAD { fold(a, i); a.save() },
                Kind::Loose(t) => shell::open(&t.path),
                Kind::Calendar(o) => { if k == 1 { *o -= 1 } else if k == 2 { *o += 1 } else { *o = 0 } a.paint(i) }
                _ => {}
            }
        }
        WM_MOUSEWHEEL => {
            let d = ((w.0 >> 16) & 0xffff) as i16 as f32 / 120.0;
            match &mut a.panels[i].kind { Kind::Box(b) => { b.scroll -= d * 60.0; a.paint(i) } Kind::Calendar(o) => { *o -= d.signum() as i32; a.paint(i) } _ => {} }
        }
        WM_RBUTTONUP => { let k = a.hit(i, x, y); let _ = PostMessageW(Some(a.ctrl), M_MENU, WPARAM(id as usize), LPARAM(k as isize)); }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

unsafe fn dock_proc(a: &mut App, h: HWND, m: u32, w: WPARAM, l: LPARAM, x: f32) -> LRESULT {
    let at = |a: &App| a.dock_layout().0.iter().position(|s| x >= s.x && x < s.x + s.w);
    match m {
        WM_MOUSEMOVE => {
            let Some(d) = &mut a.dock else { return LRESULT(0) };
            d.mouse = x;
            if !d.inside { d.inside = true; a.start_anim() }
            let k = at(a);
            let d = a.dock.as_mut().unwrap();
            d.hover = k;
            if let Some((from, sx, moving)) = d.down {
                let moving = moving || (x - sx).abs() > 8.0;
                d.down = Some((from, sx, moving));
                if let (true, Some(to)) = (moving, k) {
                    if to != from && d.items[from].pinned && d.items[to].pinned { let it = d.items.remove(from); d.items.insert(to, it); d.down = Some((to, sx, true)) }
                }
            }
            if !a.anim { a.paint_dock() }
        }
        WM_MOUSELEAVE => { if let Some(d) = &mut a.dock { d.inside = false; d.hover = None } a.start_anim(); let _ = PostMessageW(Some(a.ctrl), M_TICK, WPARAM(0), LPARAM(0)); }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => { let k = at(a); if let Some(d) = &mut a.dock { d.down = k.map(|k| (k, x, false)) } SetCapture(h); a.paint_dock() }
        WM_LBUTTONUP => {
            let k = at(a);
            let down = a.dock.as_mut().and_then(|d| d.down.take());
            let _ = ReleaseCapture();
            match down { Some((_, _, true)) => a.save(), Some((f, _, false)) if k == Some(f) => a.activate(f), _ => {} }
            a.paint_dock();
        }
        WM_CAPTURECHANGED => if let Some(d) = &mut a.dock { d.down = None },
        WM_MBUTTONUP => if let (Some(k), Some(d)) = (at(a), &a.dock) { if !d.items[k].sep && !d.items[k].path.starts_with("bruma:") { shell::open(&d.items[k].path) } },
        WM_RBUTTONUP => { let k = at(a).map_or(-1, |k| k as isize); let _ = PostMessageW(Some(a.ctrl), M_MENU, WPARAM(DOCK as usize), LPARAM(k)); }
        WM_DROPFILES => {
            let d = HDROP(w.0 as _);
            for i in 0..DragQueryFileW(d, u32::MAX, None) { let mut b = [0u16; 1024]; let n = DragQueryFileW(d, i, Some(&mut b)); add_pin(a, &String::from_utf16_lossy(&b[..n as usize])) }
            DragFinish(d);
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
