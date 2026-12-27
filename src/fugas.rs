//! Medidor de fugas: repite cada tarea periódica y muestra los bytes que no se devuelven por vuelta.
//! `cargo test fuga_ -- --ignored --nocapture` (mejor de una en una: comparten proceso)
use super::*;
use windows::Win32::Media::Audio::*;

fn private() -> usize { unsafe {
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, std::mem::size_of_val(&m) as u32);
    m.PrivateUsage
} }
fn pump() { unsafe { let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); } } }
fn measure(name: &str, n: usize, mut f: impl FnMut(usize)) {
    for i in 0..n / 4 { f(i) }
    pump();
    let mut last = private();
    let mut out = vec![];
    for _ in 0..4 {
        for i in 0..n { f(i) }
        pump();
        let now = private();
        out.push((now as f64 - last as f64) / n as f64);
        last = now;
    }
    println!("{name:<12} n={n:<6} B/vuelta por tramo: {:?}  total {:.1} MB", out.iter().map(|v| v.round()).collect::<Vec<_>>(), last as f64 / 1048576.0);
}
fn mta() { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } }
fn sta() { unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); } }
fn sound() -> IMMDeviceEnumerator { unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap() } }

#[test] #[ignore] fn fuga_volumen() { mta(); let e = sound(); measure("volumen", 1500, |_| unsafe { for f in [eRender, eCapture] { let _ = status::endpoint(&e, f).and_then(|v| status::level(&v)); } }) }
#[test] #[ignore] fn fuga_salidas() { mta(); let e = sound(); measure("salidas", 400, |_| unsafe { status::outputs(&e); }) }
#[test] #[ignore] fn fuga_red() { mta(); measure("red", 400, |_| { status::net(); }) }
#[test] #[ignore] fn fuga_musica() {
    mta();
    let m = windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|a| a.join()).ok();
    println!("hay música: {}", status::media(&m).is_some());
    measure("musica", 600, |_| { status::media(&m); })
}
#[test] #[ignore] fn fuga_dibujo() {
    sta();
    let mut g = Gfx::new(1.0).unwrap();
    measure("dibujo", 1500, |i| { if g.begin(300, 140) { g.rim(rc(0.0, 0.0, 300.0, 140.0), 20.0); g.text(&format!("{} MB {}", i % 997, i % 100), rc(0.0, 0.0, 200.0, 40.0), 14.0, 400, Al::L, WHITE, 1.0); g.end(HWND::default(), 0, 0, 1.0) } })
}
#[test] #[ignore] fn fuga_vidrio() { unsafe {
    sta();
    let inst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain_proc), hInstance: inst, lpszClassName: w!("BrumaVidrio"), ..Default::default() });
    let c = Comp::new().unwrap();
    let v = Glass::new(&c, w!("BrumaVidrio"), false).unwrap();
    measure("vidrio mover", 2000, |i| { v.panel(40.0, 40.0, 300.0 + (i % 50) as f32, 200.0, 20.0); v.opacity((i % 10) as f32 / 10.0); if i % 20 == 0 { std::thread::sleep(std::time::Duration::from_millis(1)); pump() } });
    measure("vidrio crear", 60, |_| { let v = Glass::new(&c, w!("BrumaVidrio"), false).unwrap(); v.panel(40.0, 40.0, 300.0, 200.0, 20.0); drop(v); std::thread::sleep(std::time::Duration::from_millis(15)); pump() });
} }
#[test] #[ignore] fn fuga_ventanas() { sta(); measure("ventanas", 300, |_| { for h in shell::top_windows() { if shell::is_app_window(h) { shell::app_of(h); } shell::title(h); shell::class_of(h); } bar::taskbar_state(); }) }
#[test] #[ignore] fn fuga_fondo() { sta(); measure("color fondo", 15, |_| { shell::desktop_color(); }) }
#[test] #[ignore] fn fuga_iconos() { sta(); let w = "C:\\Windows\\explorer.exe"; measure("iconos", 100, |_| { shell::icon(w, 96, false); shell::target(w); }) }
/// Saltos: memoria que queda tras la primera y la quinta vez. Rutas en BRUMA_PRUEBA, separadas por |.
fn step(name: &str, mut f: impl FnMut()) {
    let a = private(); f(); pump(); std::thread::sleep(std::time::Duration::from_millis(1500));
    let b = private(); for _ in 0..4 { f(); pump() } std::thread::sleep(std::time::Duration::from_millis(1500));
    println!("salto {name:<40} 1.ª {:+.2} MB, 5.ª {:+.2} MB", (b as f64 - a as f64) / 1048576.0, (private() as f64 - a as f64) / 1048576.0);
}
#[test] #[ignore] fn salto_miniatura() { sta(); for p in std::env::var("BRUMA_PRUEBA").unwrap().split('|') { step(shell::file_name(p), || { println!("  {:?}", shell::icon(&p.replace('/', "\\"), 72, false).map(|x| (x.w, x.h))) }) } }
#[test] #[ignore] fn salto_abrir() { sta(); step("abrir programa", || shell::open(r"C:\Windows\System32\rundll32.exe")) }
#[test] #[ignore] fn salto_fondo() { sta(); step("color del fondo", || { let _ = shell::desktop_color(); }) }
