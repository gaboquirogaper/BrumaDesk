//! Clima (Open-Meteo, sin cuenta ni clave). Apagado de fábrica: es lo único de Bruma que usa internet.
//! La consulta la hace un proceso ayudante que se cierra al terminar.
use super::*;
use std::io::Write;
use windows::Data::Json::*;
use std::ffi::c_void;

#[derive(Clone, PartialEq, Debug)]
pub struct Day { pub week: usize, pub code: u32, pub max: f32, pub min: f32 }
#[derive(Clone, PartialEq, Debug)]
pub struct Weather { pub temp: f32, pub code: u32, pub day: bool, pub days: Vec<Day> }
#[derive(Default)]
pub struct Sky { pub now: Option<Weather>, pub fail: bool, wait: u32, busy: bool }
static NEWS: Mutex<Option<Option<Weather>>> = Mutex::new(None);

pub fn sky(code: u32) -> &'static str {
    match code { 0 => "Despejado", 1 => "Casi despejado", 2 => "Parcialmente nublado", 3 => "Nublado", 45 | 48 => "Niebla", 51..=57 => "Llovizna", 61 | 80 => "Lluvia ligera", 63 | 81 => "Lluvia", 65 | 82 => "Lluvia fuerte", 66 | 67 => "Lluvia helada", 71..=77 | 85 | 86 => "Nieve", 95..=99 => "Tormenta", _ => "Sin datos" }
}
/// Día de la semana (0 = domingo) de una fecha AAAA-MM-DD.
fn weekday(d: &str) -> Option<usize> {
    let mut p = d.split('-').map(|v| v.parse::<i32>().ok());
    let (y, m, n) = (p.next()??, p.next()??, p.next()??);
    if !(1..=12).contains(&m) { return None }
    Some(((layout::first_weekday(y, m) + n) % 7) as usize) // first_weekday cuenta desde el lunes
}
/// Texto que manda el ayudante: primera línea ahora, y luego un día por línea.
fn read(t: &str) -> Option<Weather> {
    let mut l = t.lines();
    let h: Vec<&str> = l.next()?.split('|').collect();
    let days = l.filter_map(|l| { let v: Vec<&str> = l.split('|').collect(); Some(Day { week: weekday(v.first()?)?, code: v.get(1)?.parse::<f32>().ok()? as u32, max: v.get(2)?.parse().ok()?, min: v.get(3)?.parse().ok()? }) }).collect();
    Some(Weather { temp: h.first()?.parse().ok()?, code: h.get(1)?.parse::<f32>().ok()? as u32, day: *h.get(2)? != "0", days })
}
/// Lee una dirección https con WinHTTP, que comprueba el certificado del servidor.
/// Se carga al momento, para que Bruma no lo tenga en memoria.
fn get(url: &str) -> Result<JsonObject> { unsafe {
    type Open = unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, u32) -> *mut c_void;
    type Connect = unsafe extern "system" fn(*mut c_void, PCWSTR, u16, u32) -> *mut c_void;
    type Request = unsafe extern "system" fn(*mut c_void, PCWSTR, PCWSTR, PCWSTR, PCWSTR, *const PCWSTR, u32) -> *mut c_void;
    type Send = unsafe extern "system" fn(*mut c_void, PCWSTR, u32, *const c_void, u32, u32, usize) -> BOOL;
    type Receive = unsafe extern "system" fn(*mut c_void, *mut c_void) -> BOOL;
    type Query = unsafe extern "system" fn(*mut c_void, u32, PCWSTR, *mut c_void, *mut u32, *mut u32) -> BOOL;
    type Read = unsafe extern "system" fn(*mut c_void, *mut c_void, u32, *mut u32) -> BOOL;
    let dll = LoadLibraryExW(w!("winhttp.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
    macro_rules! f { ($t:ty, $n:literal) => { std::mem::transmute::<unsafe extern "system" fn() -> isize, $t>(GetProcAddress(dll, s!($n)).ok_or(E_NOTIMPL)?) } }
    let some = |h: *mut c_void| if h.is_null() { Err(Error::from_thread()) } else { Ok(h) };
    let (host, path) = url.trim_start_matches("https://").split_once('/').ok_or(E_INVALIDARG)?;
    let (host, path) = (HSTRING::from(host), HSTRING::from(format!("/{path}")));
    let none = PCWSTR::null();
    // 4: proxy automático del sistema. 0x00800000: siempre https.
    let s = some(f!(Open, "WinHttpOpen")(w!("BrumaDesk"), 4, none, none, 0))?;
    let c = some(f!(Connect, "WinHttpConnect")(s, PCWSTR(host.as_ptr()), 443, 0))?;
    let r = some(f!(Request, "WinHttpOpenRequest")(c, w!("GET"), PCWSTR(path.as_ptr()), none, none, std::ptr::null(), 0x0080_0000))?;
    f!(Send, "WinHttpSendRequest")(r, none, 0, std::ptr::null(), 0, 0, 0).ok()?;
    f!(Receive, "WinHttpReceiveResponse")(r, std::ptr::null_mut()).ok()?;
    let (mut code, mut n) = (0u32, 4u32);
    f!(Query, "WinHttpQueryHeaders")(r, 19 | 0x2000_0000, none, &mut code as *mut _ as _, &mut n, std::ptr::null_mut()).ok()?; // código de respuesta, como número
    if code != 200 { return Err(E_FAIL.into()) }
    let (read, mut out, mut b) = (f!(Read, "WinHttpReadData"), vec![], [0u8; 8192]);
    loop {
        read(r, b.as_mut_ptr() as _, 8192, &mut n).ok()?;
        if n == 0 || out.len() > 1 << 20 { break }
        out.extend_from_slice(&b[..n as usize]);
    }
    // El proceso ayudante termina enseguida: Windows cierra la conexión con él.
    JsonObject::Parse(&HSTRING::from(String::from_utf8_lossy(&out).as_ref()))
} }
/// Codifica el texto para una dirección web.
fn escape(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
fn forecast(lat: f32, lon: f32) -> Result<String> {
    let j = get(&format!("https://api.open-meteo.com/v1/forecast?latitude={lat:.2}&longitude={lon:.2}&current=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=5"))?;
    let c = j.GetNamedObject(h!("current"))?;
    let n = |k: &HSTRING| c.GetNamedNumber(k);
    let mut out = format!("{}|{}|{}\n", n(h!("temperature_2m"))?, n(h!("weather_code"))?, n(h!("is_day"))?);
    let d = j.GetNamedObject(h!("daily"))?;
    let (t, w, a, b) = (d.GetNamedArray(h!("time"))?, d.GetNamedArray(h!("weather_code"))?, d.GetNamedArray(h!("temperature_2m_max"))?, d.GetNamedArray(h!("temperature_2m_min"))?);
    for i in 0..t.Size()? { out += &format!("{}|{}|{}|{}\n", t.GetStringAt(i)?, w.GetNumberAt(i)?, a.GetNumberAt(i)?, b.GetNumberAt(i)?) }
    Ok(out)
}
fn cities(q: &str) -> Result<String> {
    let j = get(&format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=7&language=es&format=json", escape(q)))?;
    let Ok(v) = j.GetNamedArray(h!("results")) else { return Ok(String::new()) }; // sin coincidencias
    let mut out = String::new();
    for i in 0..v.Size()? {
        let o = v.GetObjectAt(i)?;
        let s = |k: &HSTRING| o.GetNamedString(k).map(|s| s.to_string().replace(['\t', '\n', '|'], " ")).unwrap_or_default();
        let (r, p) = (s(h!("admin1")), s(h!("country")));
        out += &format!("{}\t{}\t{}\t{}\n", s(h!("name")), if r.is_empty() { p } else { format!("{r}, {p}") }, o.GetNamedNumber(h!("latitude"))?, o.GetNamedNumber(h!("longitude"))?);
    }
    Ok(out)
}
/// Lado del ayudante. Sale con error si no hay respuesta en 20 segundos.
pub fn helper(args: &[String]) {
    std::thread::spawn(|| { std::thread::sleep(std::time::Duration::from_secs(20)); std::process::exit(2) });
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let f = |i: usize| args.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let r = if args[1] == "--clima" { forecast(f(2), f(3)) } else { cities(args.get(2).map_or("", |s| s)) };
    match r { Ok(t) => { let _ = std::io::stdout().write_all(t.as_bytes()); } Err(_) => std::process::exit(1) }
}
fn call(args: &[&str]) -> Option<String> {
    let o = std::process::Command::new(std::env::current_exe().ok()?).args(args).stdin(std::process::Stdio::null()).output().ok()?;
    if o.status.success() { String::from_utf8(o.stdout).ok() } else { None }
}
/// Busca ciudades sin detener la interfaz. La respuesta llega a la ventana del buscador.
pub fn search_city(q: String, gen: u32, ctrl: isize) {
    std::thread::spawn(move || {
        let r = call(&["--ciudad", &q]).map(|t| t.lines().filter_map(|l| { let (n, p) = l.split_once('\t')?; Some(search::Hit { sort: search::Sort::Folder, name: n.into(), path: p.into(), score: 0 }) }).collect::<Vec<_>>());
        if gen != search::GEN.load(std::sync::atomic::Ordering::Relaxed) { return }
        *finder::FOUND.lock().unwrap() = Some((gen, r));
        unsafe { let _ = PostMessageW(Some(HWND(ctrl as _)), M_FOUND, WPARAM(0), LPARAM(0)); }
    });
}
/// Dibujo del cielo, centrado en (x, y). `z` es la mitad del ancho.
fn draw(g: &mut Gfx, code: u32, day: bool, x: f32, y: f32, z: f32) {
    const SUN: Rgb = [1.0, 0.80, 0.36];
    let light = g.light();
    let cloud: Rgb = if light { [0.62, 0.68, 0.80] } else { [0.92, 0.94, 0.99] };
    let drop: Rgb = if light { [0.16, 0.42, 0.85] } else { [0.50, 0.78, 1.0] };
    let ball = |g: &Gfx, cx: f32, cy: f32, r: f32, c: Rgb| g.fill(rc(cx - r, cy - r, 2.0 * r, 2.0 * r), r, c, 1.0);
    let star = |g: &mut Gfx, cx: f32, cy: f32, r: f32| if day {
        for k in 0..8 { let (s, c) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos(); g.line(cx + c * r * 1.4, cy + s * r * 1.4, cx + c * r * 1.8, cy + s * r * 1.8, r * 0.2, SUN, 1.0) }
        ball(g, cx, cy, r, SUN)
    } else { g.text("\u{E708}", rc(cx - 2.0 * r, cy - 2.0 * r, 4.0 * r, 4.0 * r), r * 2.4, ICONS, Al::C, if light { [0.35, 0.40, 0.62] } else { [0.86, 0.88, 1.0] }, 1.0) };
    let puff = |g: &Gfx, cx: f32, cy: f32, r: f32| { ball(g, cx - r * 0.62, cy + r * 0.12, r * 0.44, cloud); ball(g, cx + r * 0.05, cy - r * 0.18, r * 0.62, cloud); ball(g, cx + r * 0.66, cy + r * 0.14, r * 0.42, cloud); g.fill(rc(cx - r * 0.72, cy + r * 0.1, r * 1.48, r * 0.46), r * 0.23, cloud, 1.0) };
    match code {
        0 | 1 => star(g, x, y, z * 0.5),
        2 => { star(g, x + z * 0.32, y - z * 0.28, z * 0.38); puff(g, x - z * 0.12, y + z * 0.18, z * 0.78) }
        45 | 48 => { puff(g, x, y - z * 0.22, z * 0.75); for k in 0..2 { g.line(x - z * 0.7, y + z * (0.42 + k as f32 * 0.28), x + z * 0.7, y + z * (0.42 + k as f32 * 0.28), z * 0.12, cloud, 0.8) } }
        3 => puff(g, x, y, z * 0.95),
        _ => {
            puff(g, x, y - z * 0.22, z * 0.82);
            if (71..=77).contains(&code) || code == 85 || code == 86 { for (k, h) in [(-0.45, 0.5), (0.0, 0.72), (0.45, 0.5)] { ball(g, x + z * k, y + z * h, z * 0.1, if light { drop } else { WHITE }) } }
            else if code >= 95 { for (a, b, c, d) in [(0.1, 0.22, -0.16, 0.56), (-0.16, 0.56, 0.14, 0.52), (0.14, 0.52, -0.1, 0.92)] { g.line(x + z * a, y + z * b, x + z * c, y + z * d, z * 0.13, SUN, 1.0) } }
            else { for k in [-0.42, 0.0, 0.42] { g.line(x + z * k + z * 0.08, y + z * 0.4, x + z * k - z * 0.08, y + z * 0.78, z * 0.12, drop, 1.0) } }
        }
    }
}
pub fn paint(g: &mut Gfx, k: &Sky, city: &str) {
    g.text(city, rc(20.0, 10.0, 190.0, 24.0), 13.5, 600, Al::L, WHITE, 0.96);
    let Some(w) = &k.now else {
        g.text(if city.is_empty() { "Clic para elegir tu ciudad" } else if k.fail { "Sin conexión. Se reintenta solo." } else { "Consultando…" }, rc(20.0, 60.0, 260.0, 60.0), 13.5, 400, Al::C, WHITE, 0.75);
        return
    };
    g.text(&format!("{:.0}°", w.temp), rc(20.0, 32.0, 140.0, 58.0), 48.0, 300, Al::L, WHITE, 0.97);
    g.text(sky(w.code), rc(20.0, 88.0, 170.0, 20.0), 13.0, 400, Al::L, WHITE, 0.85);
    draw(g, w.code, w.day, 238.0, 60.0, 36.0);
    g.line(20.0, 116.0, 280.0, 116.0, 1.0, WHITE, 0.12);
    for (i, d) in w.days.iter().skip(1).take(4).enumerate() {
        let x = 14.0 + i as f32 * 68.0;
        g.text(&DAYS[d.week].chars().take(3).collect::<String>(), rc(x, 121.0, 68.0, 20.0), 12.0, 400, Al::C, WHITE, 0.72);
        draw(g, d.code, true, x + 34.0, 154.0, 13.0);
        g.text(&format!("{:.0}°  {:.0}°", d.max, d.min), rc(x, 170.0, 68.0, 20.0), 12.0, 600, Al::C, WHITE, 0.92);
    }
    g.text(if k.fail { "Open-Meteo · sin conexión" } else { "Open-Meteo" }, rc(150.0, 97.0, 130.0, 16.0), 10.0, 400, Al::R, WHITE, 0.55);
}

impl App {
    fn has_sky(&self) -> bool { self.panels.iter().any(|p| matches!(p.kind, Kind::Weather)) }
    /// Cada segundo: consulta al encender el widget y luego cada 30 minutos (5 si falló).
    pub fn sky_second(&mut self) {
        if DEMO || self.sky.busy || !self.has_sky() { return }
        if self.sky.wait > 0 { self.sky.wait -= 1; return }
        let Some((_, lat, lon)) = self.cfg.city.clone() else { return };
        self.sky.busy = true;
        let ctrl = self.ctrl.0 as isize;
        std::thread::spawn(move || {
            let r = call(&["--clima", &lat.to_string(), &lon.to_string()]).and_then(|t| read(&t));
            *NEWS.lock().unwrap() = Some(r);
            unsafe { let _ = PostMessageW(Some(HWND(ctrl as _)), M_SKY, WPARAM(0), LPARAM(0)); }
        });
    }
    pub fn sky_ready(&mut self) {
        let Some(r) = NEWS.lock().unwrap().take() else { return };
        self.sky.busy = false;
        self.sky.fail = r.is_none();
        self.sky.wait = if r.is_some() { 1800 } else { 300 };
        if r.is_some() { self.sky.now = r }
        self.paint_sky();
    }
    pub fn paint_sky(&mut self) { for i in 0..self.panels.len() { if matches!(self.panels[i].kind, Kind::Weather) { self.paint(i) } } }
    pub fn set_city(&mut self, h: &search::Hit) {
        let v: Vec<&str> = h.path.split('\t').collect();
        let (Some(lat), Some(lon)) = (v.get(1).and_then(|v| v.parse().ok()), v.get(2).and_then(|v| v.parse().ok())) else { return };
        self.cfg.city = Some((h.name.clone(), lat, lon));
        (self.sky.now, self.sky.wait) = (None, 0);
        if !self.has_sky() { if let Some(w) = self.cfg.widgets.iter_mut().find(|w| w.kind == "clima") { w.on = true; let w = w.clone(); self.add_widget(&w); } }
        self.paint_sky();
        self.save();
    }
}
#[cfg(feature = "demo")]
pub fn demo() -> Weather { Weather { temp: 24.0, code: 2, day: true, days: [(0, 2, 26.0, 17.0), (1, 0, 27.0, 18.0), (2, 61, 23.0, 16.0), (3, 95, 21.0, 15.0), (4, 3, 25.0, 17.0)].map(|(week, code, max, min)| Day { week, code, max, min }).to_vec() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lee_la_respuesta() {
        let w = read("23.6|2|1\n2026-12-27|61|28.1|19.4\n2026-12-28|0|30|20\nmal|1\n").unwrap();
        assert_eq!((w.temp, w.code, w.day, w.days.len()), (23.6, 2, true, 2));
        assert_eq!((w.days[0].week, w.days[1].week), (0, 1)); // domingo y lunes
        assert!(read("").is_none() && read("x|y").is_none());
        assert_eq!(escape("Año 1"), "A%C3%B1o%201");
    }
    /// Consulta real a Open-Meteo con una ciudad cualquiera.
    #[test]
    #[ignore]
    fn internet_clima() { unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let c = cities("Quito").unwrap();
        println!("{c}");
        let v: Vec<&str> = c.lines().next().unwrap().split('\t').collect();
        let w = read(&forecast(v[2].parse().unwrap(), v[3].parse().unwrap()).unwrap()).unwrap();
        println!("{w:?}");
        assert_eq!(w.days.len(), 5);
        assert_eq!(cities("zzqqxxyy").unwrap(), "");
    } }
}
