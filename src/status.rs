//! Estado del sistema (sonido, micrófono, red, batería, música) en un hilo propio; avisa solo cuando algo cambia.
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Media::Control::*;
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Power::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Status {
    pub vol: u8, pub mute: bool, pub mic: Option<(u8, bool)>, pub net: Option<(bool, String)>, pub battery: Option<(u8, bool)>,
    /// Salidas de sonido activas (identificador, nombre) y la que está en uso.
    pub outs: Vec<(String, String)>, pub out: String,
    pub media: Option<(String, String, bool)>,
}
pub enum Cmd { Out(String), Vol(u8), Mute(bool), Mic(u8), MicMute(bool), Play, Next, Prev, Refresh }
pub static NOW: Mutex<Option<Status>> = Mutex::new(None);

pub unsafe fn endpoint(e: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<IAudioEndpointVolume> { e.GetDefaultAudioEndpoint(flow, eConsole)?.Activate(CLSCTX_ALL, None) }
pub unsafe fn level(v: &IAudioEndpointVolume) -> Result<(u8, bool)> { Ok(((v.GetMasterVolumeLevelScalar()? * 100.0).round() as u8, v.GetMute()?.as_bool())) }

unsafe fn text(p: PWSTR) -> String { let t = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); t }
pub unsafe fn outputs(e: &IMMDeviceEnumerator) -> Vec<(String, String)> {
    let Ok(c) = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return vec![] };
    let name = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    (0..c.GetCount().unwrap_or(0)).filter_map(|i| {
        let d = c.Item(i).ok()?;
        Some((text(d.GetId().ok()?), d.OpenPropertyStore(STGM_READ).ok()?.GetValue(&name).ok()?.to_string()))
    }).collect()
}
/// Cambia la salida predeterminada. Windows no publica esta función; es la misma interfaz que usan los selectores de sonido conocidos.
unsafe fn set_output(id: &str) -> Result<()> {
    let u: IUnknown = CoCreateInstance(&GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9), None, CLSCTX_ALL)?;
    let mut p = std::ptr::null_mut::<std::ffi::c_void>();
    u.query(&GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8), &mut p).ok()?;
    let own = IUnknown::from_raw(p); // se libera sola al terminar
    type SetDefault = unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT;
    let vtable = *(own.as_raw() as *const *const usize);
    let f: SetDefault = std::mem::transmute(*vtable.add(13));
    let id = HSTRING::from(id);
    for role in [eConsole, eMultimedia] { f(own.as_raw(), PCWSTR(id.as_ptr()), role).ok()? }
    Ok(())
}

pub fn media(m: &Option<GlobalSystemMediaTransportControlsSessionManager>) -> Option<(GlobalSystemMediaTransportControlsSession, String, String, bool)> {
    let s = m.as_ref()?.GetCurrentSession().ok()?;
    let p = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let play = s.GetPlaybackInfo().ok()?.PlaybackStatus().ok()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let (t, a) = (p.Title().ok()?.to_string(), p.Artist().map(|a| a.to_string()).unwrap_or_default());
    if t.is_empty() { None } else { Some((s, t, a, play)) }
}
pub fn net() -> Option<(bool, String)> {
    let p = NetworkInformation::GetInternetConnectionProfile().ok()?;
    Some((p.IsWlanConnectionProfile().unwrap_or(false), p.ProfileName().map(|n| n.to_string()).unwrap_or_default()))
}

pub fn start(hwnd: isize, msg: u32) -> mpsc::Sender<Cmd> {
    let (tx, rx) = mpsc::channel::<Cmd>();
    if cfg!(feature = "demo") { std::mem::forget(rx); return tx }
    std::thread::Builder::new().stack_size(512 * 1024).spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return };
        let man = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|a| a.join()).ok();
        let (mut last, mut cur, mut slow) = (Status::default(), Status::default(), None::<Instant>);
        let nil = std::ptr::null();
        loop {
            // Ajustes pedidos desde la interfaz: de cada arrastre solo importa el último valor.
            let mut todo = vec![];
            match rx.recv_timeout(Duration::from_millis(1000)) { Ok(c) => todo.push(c), Err(mpsc::RecvTimeoutError::Timeout) => {} Err(_) => return }
            while let Ok(c) = rx.try_recv() { todo.push(c) }
            let acted = !todo.is_empty();
            for c in &todo { if let Cmd::Out(id) = c { let _ = set_output(id); slow = None } }
            let (out, mic) = (endpoint(&en, eRender), endpoint(&en, eCapture));
            for c in todo {
                match c {
                    Cmd::Vol(v) => if let Ok(o) = &out { let _ = o.SetMasterVolumeLevelScalar(v.min(100) as f32 / 100.0, nil); let _ = o.SetMute(false, nil); },
                    Cmd::Mute(m) => if let Ok(o) = &out { let _ = o.SetMute(m, nil); },
                    Cmd::Mic(v) => if let Ok(o) = &mic { let _ = o.SetMasterVolumeLevelScalar(v.min(100) as f32 / 100.0, nil); },
                    Cmd::MicMute(m) => if let Ok(o) = &mic { let _ = o.SetMute(m, nil); },
                    Cmd::Refresh => slow = None,
                    Cmd::Out(_) => {}
                    k => if let Some((s, ..)) = media(&man) {
                        let r = match k { Cmd::Next => s.TrySkipNextAsync(), Cmd::Prev => s.TrySkipPreviousAsync(), _ => s.TryTogglePlayPauseAsync() };
                        let _ = r.and_then(|a| a.join());
                        std::thread::sleep(Duration::from_millis(200));
                    },
                }
            }
            if let Some((v, m)) = out.ok().and_then(|o| level(&o).ok()) { cur.vol = v; cur.mute = m }
            cur.out = en.GetDefaultAudioEndpoint(eRender, eConsole).and_then(|d| d.GetId()).map(|p| text(p)).unwrap_or_default();
            cur.mic = mic.ok().and_then(|o| level(&o).ok());
            cur.media = media(&man).map(|(_, t, a, p)| (t, a, p));
            if slow.is_none_or(|t| t.elapsed().as_secs() >= 8) {
                slow = Some(Instant::now());
                cur.net = net();
                cur.outs = outputs(&en);
                let mut b = SYSTEM_POWER_STATUS::default();
                cur.battery = if GetSystemPowerStatus(&mut b).is_ok() && b.BatteryFlag & 128 == 0 && b.BatteryLifePercent <= 100 { Some((b.BatteryLifePercent, b.ACLineStatus == 1)) } else { None };
            }
            if cur != last || acted {
                last = cur.clone();
                *NOW.lock().unwrap() = Some(cur.clone());
                let _ = PostMessageW(Some(HWND(hwnd as _)), msg, WPARAM(0), LPARAM(0));
            }
        }
    }).ok();
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Reelige la salida ya activa: comprueba la llamada real sin cambiar el sonido. `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn elegir_salida_actual() { unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        let now = || text(e.GetDefaultAudioEndpoint(eRender, eConsole).unwrap().GetId().unwrap());
        let id = now();
        println!("{:?}", outputs(&e).iter().map(|o| (&o.1, o.0 == id)).collect::<Vec<_>>());
        set_output(&id).unwrap();
        assert_eq!(now(), id);
        assert!(set_output("no-existe").is_err());
    } }
}
