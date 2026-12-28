//! Dibujo 2D por software: no crea dispositivo de GPU en el proceso (ahorra RAM).
use std::collections::HashMap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::{Matrix3x2, Vector2};

pub type Rgb = [f32; 3];
/// "Grosor" especial: usa la fuente de iconos de Windows 11.
pub const ICONS: i32 = 1;
/// Color del texto y los trazos. En un tema claro se dibuja con la tinta oscura del tema.
pub const WHITE: Rgb = [1.0, 1.0, 1.0];
/// Blanco de verdad, para lo que no depende del tema.
pub const PAPER: Rgb = [0.996, 0.996, 0.996];
/// Velo que da contraste bajo el texto. Cada tema tiene el suyo.
pub const VEIL: Rgb = [0.03, 0.035, 0.05];
/// Color legible encima del acento.
pub fn on(c: Rgb) -> Rgb { if c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11 > 0.5 { [0.03, 0.04, 0.07] } else { PAPER } }
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Al { L, C, R }
pub fn rc(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F { D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h } }

/// Lienzo que crece hasta el mayor tamaño pedido.
struct Canvas { dc: HDC, bmp: HBITMAP, none: HGDIOBJ, cap: (i32, i32) }
impl Canvas {
    fn new() -> Canvas { Canvas { dc: unsafe { CreateCompatibleDC(None) }, bmp: HBITMAP::default(), none: HGDIOBJ::default(), cap: (0, 0) } }
    fn fit(&mut self, w: i32, h: i32) -> bool { unsafe {
        if w <= self.cap.0 && h <= self.cap.1 { return true }
        let (cw, ch) = (w.max(self.cap.0), h.max(self.cap.1));
        self.free();
        let mut bits = std::ptr::null_mut();
        let Ok(b) = CreateDIBSection(None, &bmi(cw, ch), DIB_RGB_COLORS, &mut bits, None, 0) else { return false };
        self.none = SelectObject(self.dc, b.into());
        (self.bmp, self.cap) = (b, (cw, ch));
        true
    } }
    fn free(&mut self) { unsafe {
        if self.bmp.is_invalid() { return }
        SelectObject(self.dc, self.none);
        let _ = DeleteObject(self.bmp.into());
        (self.bmp, self.cap) = (HBITMAP::default(), (0, 0));
    } }
}
pub struct Gfx {
    ink: Rgb, veil: Rgb,
    /// Redondeo de los paneles.
    pub rad: f32,
    dw: IDWriteFactory, rt: ID2D1DCRenderTarget, brush: ID2D1SolidColorBrush, wide: Canvas, tall: Canvas, dc: HDC, cur: (i32, i32),
    pub scale: f32, fonts: HashMap<(u32, i32, Al), IDWriteTextFormat>,
}
impl Gfx {
    pub fn new(scale: f32) -> Result<Gfx> { unsafe {
        let f: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let rt = f.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0, dpiY: 96.0, ..Default::default() })?;
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let brush = rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
        Ok(Gfx { ink: WHITE, veil: VEIL, rad: 20.0, dw, rt, brush, wide: Canvas::new(), tall: Canvas::new(), dc: HDC::default(), cur: (0, 0), scale, fonts: HashMap::new() })
    } }
    pub fn begin(&mut self, w: i32, h: i32) -> bool { unsafe {
        // Barras y paneles van en lienzos distintos: uno común mediría el ancho de la barra por el alto de la caja más alta.
        let c = if w > 3 * h { &mut self.wide } else { &mut self.tall };
        if !c.fit(w, h) { return false }
        self.dc = c.dc;
        self.cur = (w, h);
        if self.rt.BindDC(self.dc, &RECT { left: 0, top: 0, right: w, bottom: h }).is_err() { return false }
        self.rt.BeginDraw();
        self.rt.SetTransform(&Matrix3x2 { M11: self.scale, M12: 0.0, M21: 0.0, M22: self.scale, M31: 0.0, M32: 0.0 });
        self.rt.Clear(Some(&D2D1_COLOR_F::default()));
        true
    } }
    pub fn end(&mut self, hwnd: HWND, x: i32, y: i32, alpha: f32) { unsafe {
        let _ = self.rt.EndDraw(None, None);
        let bl = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = UpdateLayeredWindow(hwnd, None, Some(&POINT { x, y }), Some(&SIZE { cx: self.cur.0, cy: self.cur.1 }), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&bl), ULW_ALPHA);
    } }
    pub fn skin(&mut self, t: &crate::theme::Theme) { (self.ink, self.veil, self.rad) = (t.ink, t.veil, t.rad) }
    pub fn light(&self) -> bool { self.ink != WHITE }
    fn col(&self, c: Rgb, a: f32) { unsafe { let c = if c == WHITE { self.ink } else if c == VEIL { self.veil } else { c }; self.brush.SetColor(&D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a }) } }
    pub fn fill(&self, r: D2D_RECT_F, rad: f32, c: Rgb, a: f32) { unsafe {
        self.col(c, a);
        self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, &self.brush)
    } }
    /// Filo de luz: más claro arriba, casi invisible abajo.
    pub fn rim(&self, r: D2D_RECT_F, rad: f32) { unsafe {
        let st = |p, a| D2D1_GRADIENT_STOP { position: p, color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a } };
        let Ok(g) = self.rt.CreateGradientStopCollection(&[st(0.0, 0.42), st(0.35, 0.13), st(1.0, 0.09)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
        let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: r.left, Y: r.top }, endPoint: Vector2 { X: r.left + 30.0, Y: r.bottom } };
        let Ok(b) = self.rt.CreateLinearGradientBrush(&p, None, &g) else { return };
        let i = 0.5;
        let rr = D2D_RECT_F { left: r.left + i, top: r.top + i, right: r.right - i, bottom: r.bottom - i };
        self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rr, radiusX: rad - i, radiusY: rad - i }, &b, 1.0, None);
    } }
    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, w: f32, c: Rgb, a: f32) { unsafe {
        self.col(c, a);
        self.rt.DrawLine(Vector2 { X: x1, Y: y1 }, Vector2 { X: x2, Y: y2 }, &self.brush, w, None)
    } }
    pub fn ring(&self, x: f32, y: f32, r: f32, w: f32, c: Rgb, a: f32) { unsafe {
        self.col(c, a);
        self.rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: r, radiusY: r }, &self.brush, w, None)
    } }
    /// Libera el lienzo de paneles; se vuelve a crear del tamaño justo al dibujar.
    pub fn trim(&mut self) { self.tall.free() }
    pub fn measure(&mut self, s: &str, size: f32, weight: i32) -> f32 { unsafe {
        let Some(f) = self.font(size, weight, Al::L) else { return 0.0 };
        let u: Vec<u16> = s.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        match self.dw.CreateTextLayout(&u, &f, 9000.0, 100.0) { Ok(l) => { let _ = l.GetMetrics(&mut m); m.widthIncludingTrailingWhitespace } Err(_) => 0.0 }
    } }
    pub fn text(&mut self, s: &str, r: D2D_RECT_F, size: f32, weight: i32, al: Al, c: Rgb, a: f32) { unsafe {
        let Some(f) = self.font(size, weight, al) else { return };
        // La tinta oscura sobre vidrio claro necesita más cuerpo para leerse igual.
        self.col(c, if c == WHITE && self.light() { a + (1.0 - a) * 0.5 } else { a });
        let u: Vec<u16> = s.encode_utf16().collect();
        self.rt.DrawText(&u, &f, &r, &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
    } }
    fn font(&mut self, size: f32, weight: i32, al: Al) -> Option<IDWriteTextFormat> { unsafe {
        let key = ((size * 10.0) as u32, weight, al);
        if !self.fonts.contains_key(&key) {
            let (face, weight) = if weight == ICONS { (w!("Segoe Fluent Icons"), 400) } else { (if size >= 20.0 { w!("Segoe UI Variable Display") } else { w!("Segoe UI Variable Text") }, weight) };
            let Ok(f) = self.dw.CreateTextFormat(face, None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("es")) else { return None };
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = f.SetTextAlignment(match al { Al::L => DWRITE_TEXT_ALIGNMENT_LEADING, Al::C => DWRITE_TEXT_ALIGNMENT_CENTER, Al::R => DWRITE_TEXT_ALIGNMENT_TRAILING });
            if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&f) {
                let _ = f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign);
            }
            self.fonts.insert(key, f);
        }
        self.fonts.get(&key).cloned()
    } }
    pub fn text_width(&self, s: &str, size: f32) -> f32 { s.chars().count() as f32 * size * 0.56 }
    pub fn bitmap(&self, px: &[u8], w: u32, h: u32) -> Option<ID2D1Bitmap> { unsafe {
        let p = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
        self.rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as _), w * 4, &p).ok()
    } }
    /// Dibuja centrado en el cuadro, conservando la proporción.
    pub fn image(&self, b: &ID2D1Bitmap, x: f32, y: f32, s: f32, a: f32) { unsafe {
        let z = b.GetSize();
        let k = s / z.width.max(z.height).max(1.0);
        let (w, h) = (z.width * k, z.height * k);
        self.rt.DrawBitmap(b, Some(&rc(x + (s - w) / 2.0, y + (s - h) / 2.0, w, h)), a, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
    } }
    /// Marco redondeado de un solo color.
    pub fn frame(&self, r: D2D_RECT_F, rad: f32, w: f32, c: Rgb, a: f32) { unsafe {
        self.col(c, a);
        self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, &self.brush, w, None)
    } }
    /// Imagen con esquinas redondeadas, centrada. `full` llena el cuadro; si no, se ve completa.
    pub fn cover(&self, b: &ID2D1Bitmap, r: D2D_RECT_F, rad: f32, full: bool) { unsafe {
        let z = b.GetSize();
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (kx, ky) = (w / z.width.max(1.0), h / z.height.max(1.0));
        let k = if full { kx.max(ky) } else { kx.min(ky) };
        let (iw, ih) = (z.width * k, z.height * k);
        let (x, y) = (r.left + (w - iw) / 2.0, r.top + (h - ih) / 2.0);
        let Ok(q) = self.rt.CreateBitmapBrush(b, None, None) else { return };
        q.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
        q.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x, M32: y });
        let r = if full { r } else { rc(x, y, iw, ih) };
        self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, &q);
    } }
    pub fn clip(&self, r: D2D_RECT_F) { unsafe { self.rt.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED) } }
    pub fn unclip(&self) { unsafe { self.rt.PopAxisAlignedClip() } }
}
pub fn bmi(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }
}
