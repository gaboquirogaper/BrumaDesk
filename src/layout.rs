//! Matemática pura: ampliación del dock y calendario.
pub struct Slot { pub x: f32, pub w: f32, pub size: f32 }
pub const GAP: f32 = 10.0;
pub const SEP: f32 = 15.0;

/// `seps[i]` indica separador. Devuelve casillas, inicio y ancho total. El punto bajo el cursor no se desplaza.
pub fn dock(seps: &[bool], base: f32, max: f32, amp: f32, mouse: f32, center: f32) -> (Vec<Slot>, f32, f32) {
    let bw = |s: bool| if s { SEP } else { base + GAP };
    let total: f32 = seps.iter().map(|&s| bw(s)).sum();
    let start = center - total / 2.0;
    let mx = mouse.clamp(start, start + total);
    let (mut out, mut acc, mut grown, mut anchor) = (vec![], start, 0.0f32, None);
    for &s in seps {
        let w = bw(s);
        let size = if s { 0.0 } else {
            let d = ((acc + w / 2.0 - mouse).abs() / (base * 2.6)).min(1.0);
            base + (max - base) * amp * (0.5 + 0.5 * (d * std::f32::consts::PI).cos())
        };
        let nw = if s { SEP } else { size + GAP };
        if anchor.is_none() && mx <= acc + w { anchor = Some(grown + nw * ((mx - acc) / w).clamp(0.0, 1.0)) }
        out.push(Slot { x: grown, w: nw, size });
        acc += w;
        grown += nw;
    }
    let s2 = mx - anchor.unwrap_or(grown);
    for o in &mut out { o.x += s2 }
    (out, s2, grown)
}

pub fn days_in(y: i32, m: i32) -> i32 {
    match m { 2 => if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 }, 4 | 6 | 9 | 11 => 30, _ => 31 }
}
/// Día de la semana del día 1 (0 = lunes).
pub fn first_weekday(y: i32, m: i32) -> i32 {
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    ((y + y / 4 - y / 100 + y / 400 + t[(m - 1) as usize] + 1) % 7 + 6) % 7
}
pub fn shift_month(y: i32, m: i32, d: i32) -> (i32, i32) { let n = y * 12 + m - 1 + d; (n.div_euclid(12), n.rem_euclid(12) + 1) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendario() {
        assert_eq!(first_weekday(2026, 12), 1); // martes
        assert_eq!(first_weekday(2027, 1), 4);  // viernes
        assert_eq!(first_weekday(2024, 2), 3);  // jueves
        assert_eq!((days_in(2024, 2), days_in(2100, 2)), (29, 28));
        assert_eq!((shift_month(2026, 12, 1), shift_month(2026, 1, -1)), ((2027, 1), (2025, 12)));
    }
    #[test]
    fn dock_reposo_y_ampliado() {
        let s = [false, false, true, false];
        let (_, x, w) = dock(&s, 46.0, 70.0, 0.0, 480.0, 500.0);
        assert!((x + w / 2.0 - 500.0).abs() < 0.01);
        let (v, _, w2) = dock(&s, 46.0, 70.0, 1.0, 480.0, 500.0);
        assert!(w2 > w && v.iter().all(|i| i.size <= 70.01));
        assert!(v.windows(2).all(|p| (p[0].x + p[0].w - p[1].x).abs() < 0.01));
        assert!(dock(&[], 46.0, 70.0, 1.0, 0.0, 0.0).0.is_empty());
    }
}
