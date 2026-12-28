//! Temas listos: color del vidrio, tinta del texto, acento y redondeo.
use crate::gfx::{Rgb, WHITE};

pub struct Theme {
    pub id: &'static str, pub name: &'static str,
    /// Color del vidrio. Sin color, sale del fondo de pantalla.
    pub glass: Option<Rgb>,
    /// Opacidad del vidrio con el ajuste de transparencia en su valor normal.
    pub solid: f32,
    pub ink: Rgb, pub veil: Rgb,
    /// Acento propio. Sin acento, sale del fondo de pantalla.
    pub accent: Option<Rgb>,
    pub rad: f32,
}
const DARK: Rgb = [0.03, 0.035, 0.05];
const NORMAL: f32 = 0.78;
pub static THEMES: [Theme; 5] = [
    Theme { id: "cristal", name: "Cristal", glass: None, solid: 1.0 - NORMAL, ink: WHITE, veil: DARK, accent: None, rad: 20.0 },
    Theme { id: "noche", name: "Noche", glass: Some([0.035, 0.043, 0.078]), solid: 0.80, ink: WHITE, veil: DARK, accent: Some([0.72, 0.64, 1.0]), rad: 12.0 },
    Theme { id: "nieve", name: "Nieve", glass: Some([0.965, 0.973, 1.0]), solid: 0.82, ink: [0.07, 0.10, 0.20], veil: [0.96, 0.97, 1.0], accent: Some([0.13, 0.33, 0.78]), rad: 26.0 },
    Theme { id: "aurora", name: "Aurora", glass: Some([0.024, 0.204, 0.235]), solid: 0.68, ink: WHITE, veil: [0.01, 0.10, 0.12], accent: Some([0.45, 0.93, 0.79]), rad: 20.0 },
    Theme { id: "brasa", name: "Brasa", glass: Some([0.30, 0.094, 0.196]), solid: 0.66, ink: WHITE, veil: [0.14, 0.04, 0.09], accent: Some([1.0, 0.75, 0.52]), rad: 20.0 },
];
pub fn get(id: &str) -> &'static Theme { THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0]) }
impl Theme {
    /// El deslizador de transparencia sigue mandando, partiendo de la opacidad propia del tema.
    pub fn alpha(&self, clear: f32) -> f32 { (1.0 - clear * (1.0 - self.solid) / NORMAL).clamp(0.05, 0.97) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opacidad_de_los_temas() {
        for t in &THEMES { assert!((t.alpha(NORMAL) - t.solid).abs() < 0.001 && t.alpha(0.3) > t.alpha(0.95)); }
        assert!((get("cristal").alpha(0.5) - 0.5).abs() < 0.001); // igual que antes de existir los temas
        assert_eq!(get("no existe").id, "cristal");
    }
    /// Contraste WCAG del texto sobre el vidrio, con el peor fondo posible detrás.
    #[test]
    fn se_puede_leer() {
        let lum = |c: Rgb| { let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }; 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]) };
        for t in THEMES.iter().filter(|t| t.glass.is_some()) {
            for back in [[0.0; 3], [0.85; 3]] {
                let (g, a) = (t.glass.unwrap(), t.solid);
                let bg = [0, 1, 2].map(|i| g[i] * a + back[i] * (1.0 - a));
                let (x, y) = (lum(t.ink), lum(bg));
                let r = (x.max(y) + 0.05) / (x.min(y) + 0.05);
                assert!(r > 4.5, "{} {r}", t.id);
            }
        }
    }
}
