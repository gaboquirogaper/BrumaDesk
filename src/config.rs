//! Configuración en texto plano (bruma.ini), junto al ejecutable.
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct BoxCfg { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub list: bool, pub folded: bool, pub title: String, pub path: String }
#[derive(Clone, Debug, PartialEq)]
pub struct WidgetCfg { pub kind: String, pub x: f32, pub y: f32, pub on: bool }
/// Archivo del escritorio que se muestra suelto en el fondo, fuera de la caja.
#[derive(Clone, Debug, PartialEq)]
pub struct LooseCfg { pub x: f32, pub y: f32, pub path: String }
#[derive(Clone, Debug, PartialEq)]
pub struct Config { pub greeted: bool, pub clear: f32, pub loose: Vec<LooseCfg>, pub dock_fixed: bool, pub icon: f32, pub explorer_alpha: u8, pub hotkey: u8, pub bar: bool, pub taskbar: u8, pub zoom: f32, pub bar_k: f32, pub box_icon: f32, pub widget_k: f32, pub hide_icons: bool, pub above: Vec<String>, pub pins: Vec<String>, pub boxes: Vec<BoxCfg>, pub widgets: Vec<WidgetCfg> }

impl Default for Config {
    fn default() -> Self { Config { greeted: false, clear: 0.78, loose: vec![], dock_fixed: false, icon: 30.0, explorer_alpha: 209, hotkey: 0, bar: true, taskbar: 255, zoom: 1.5, bar_k: 1.0, box_icon: 46.0, widget_k: 1.0, hide_icons: true, above: vec!["Sylvie".into()], pins: vec![], boxes: vec![], widgets: vec![] } }
}

pub fn file() -> PathBuf {
    let mut p = std::env::current_exe().unwrap_or_default();
    p.set_file_name("bruma.ini");
    p
}

impl Config {
    pub fn parse(t: &str) -> Config {
        let mut c = Config::default();
        for line in t.lines() {
            let Some((k, v)) = line.trim_start_matches('\u{feff}').split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "bienvenida" => c.greeted = v == "1",
                "dock_fijo" => c.dock_fixed = v == "1",
                "icono" => c.icon = num(v, 30.0).clamp(20.0, 72.0),
                "ampliacion" => c.zoom = num(v, 1.5).clamp(1.0, 2.0),
                "barra_tamano" => c.bar_k = num(v, 1.0).clamp(0.8, 1.4),
                "cajas_icono" => c.box_icon = num(v, 46.0).clamp(28.0, 72.0),
                "widgets_tamano" => c.widget_k = num(v, 1.0).clamp(0.7, 1.3),
                "ocultar_iconos" => c.hide_icons = v == "1",
                "encima" => c.above = v.split('|').map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect(),
                "explorador" => c.explorer_alpha = v.parse::<u8>().unwrap_or(209).max(153),
                "barra" => c.bar = v == "1",
                "barra_windows" => c.taskbar = v.parse().unwrap_or(255),
                "atajo" => c.hotkey = v.parse::<u8>().unwrap_or(0).min(2),
                "app" if !v.is_empty() => c.pins.push(v.into()),
                "vidrio" => c.clear = num(v, 0.78).clamp(0.3, 0.95),
                "suelto" => if let Some(((x, y), p)) = v.split_once('|').and_then(|(a, p)| Some((a.split_once(',')?, p))) { c.loose.push(LooseCfg { x: num(x, 100.0), y: num(y, 100.0), path: p.into() }) },
                "widget" => {
                    let f: Vec<&str> = v.split(',').collect();
                    if f.len() == 4 { c.widgets.push(WidgetCfg { kind: f[0].into(), x: num(f[1], 0.0), y: num(f[2], 0.0), on: f[3] == "1" }) }
                }
                "caja" => {
                    let p: Vec<&str> = v.splitn(3, '|').collect();
                    if p.len() < 3 { continue }
                    let f: Vec<&str> = p[0].split(',').collect();
                    if f.len() != 6 { continue }
                    c.boxes.push(BoxCfg { x: num(f[0], 0.0), y: num(f[1], 0.0), w: num(f[2], 300.0).max(200.0), h: num(f[3], 280.0).max(120.0),
                        list: f[4] == "1", folded: f[5] == "1", title: p[1].into(), path: p[2].into() });
                }
                _ => {}
            }
        }
        // Configuración anterior a la barra superior: dock más pequeño y paneles un poco más abajo.
        if !t.contains("barra=") {
            c.icon = 30.0;
            for w in &mut c.widgets { w.y += 20.0 }
            for b in &mut c.boxes { b.y += 20.0 }
        }
        c
    }
    pub fn text(&self) -> String {
        let b = |v: bool| if v { 1 } else { 0 };
        let mut s = format!("dock_fijo={}\nicono={}\nexplorador={}\natajo={}\nbarra={}\nbarra_windows={}\n", b(self.dock_fixed), self.icon, self.explorer_alpha, self.hotkey, b(self.bar), self.taskbar);
        s += &format!("bienvenida={}\nvidrio={}\n", b(self.greeted), self.clear);
        for l in &self.loose { s += &format!("suelto={},{}|{}\n", l.x, l.y, l.path) }
        s += &format!("ampliacion={}\nbarra_tamano={}\ncajas_icono={}\nwidgets_tamano={}\nocultar_iconos={}\nencima={}\n", self.zoom, self.bar_k, self.box_icon, self.widget_k, b(self.hide_icons), self.above.join("|"));
        for p in &self.pins { s += &format!("app={p}\n") }
        for w in &self.widgets { s += &format!("widget={},{},{},{}\n", w.kind, w.x, w.y, b(w.on)) }
        for c in &self.boxes { s += &format!("caja={},{},{},{},{},{}|{}|{}\n", c.x, c.y, c.w, c.h, b(c.list), b(c.folded), c.title.replace('|', " "), c.path) }
        s
    }
    pub fn save(&self) {
        let tmp = file().with_extension("tmp");
        if std::fs::write(&tmp, self.text()).is_ok() { let _ = std::fs::rename(tmp, file()); }
    }
}
fn num(s: &str, d: f32) -> f32 { s.trim().parse::<f32>().ok().filter(|v| v.is_finite()).unwrap_or(d) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ida_y_vuelta() {
        let mut c = Config { greeted: true, ..Config::default() };
        c.pins.push(r"C:\a=b\x.lnk".into());
        c.loose.push(LooseCfg { x: 10.0, y: 20.0, path: r"D:\a, b\c.txt".into() });
        c.widgets.push(WidgetCfg { kind: "reloj".into(), x: 1.0, y: 2.5, on: true });
        c.boxes.push(BoxCfg { x: 1.0, y: 2.0, w: 300.0, h: 280.0, list: true, folded: false, title: "Año".into(), path: r"D:\Cosas ñ".into() });
        assert_eq!(Config::parse(&c.text()), c);
    }
    #[test]
    fn migra_una_sola_vez() {
        let c = Config::parse("icono=46\nwidget=reloj,1600,20,1\n");
        assert_eq!((c.icon, c.widgets[0].y, c.bar), (30.0, 40.0, true));
        assert_eq!(Config::parse(&c.text()), c);
    }
    #[test]
    fn basura_no_rompe() { Config::parse("caja=1,2\nwidget=\nicono=NaN\nexplorador=3\n===\ncaja=a,b,c,d,e,f|t|p"); }
    #[test]
    fn explorador_nunca_ilegible() { assert_eq!(Config::parse("explorador=3").explorer_alpha, 153); }
}
