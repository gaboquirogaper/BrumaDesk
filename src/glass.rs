//! Lámina de vidrio: el compositor de Windows desenfoca en vivo lo que hay detrás.
use crate::gfx::Rgb;
use windows::core::*;
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows::UI::Color;
use windows_numerics::{Vector2, Vector3};

/// Opacidad del tinte (0 = cristal claro). La cambia el ajuste "Transparencia del vidrio".
pub static TINT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(64);
pub const MARGIN: i32 = 40;
pub struct Comp { c: Compositor, _q: DispatcherQueueController }
impl Comp {
    pub fn new() -> Result<Comp> { unsafe {
        let q = CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        Ok(Comp { c: Compositor::new()?, _q: q })
    } }
}
pub struct Glass { pub hwnd: HWND, _t: DesktopWindowTarget, root: ContainerVisual, body: ContainerVisual, back: SpriteVisual, tint: SpriteVisual,
    tint_brush: CompositionColorBrush, geo: CompositionRoundedRectangleGeometry, sh_geo: CompositionRoundedRectangleGeometry, shape: ShapeVisual, surf: CompositionVisualSurface, shade: SpriteVisual }

impl Glass {
    pub fn new(k: &Comp, class: PCWSTR, topmost: bool) -> Result<Glass> { unsafe {
        let mut ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        if topmost { ex |= WS_EX_TOPMOST }
        let hwnd = CreateWindowExW(ex, class, w!("Bruma vidrio"), WS_POPUP, 0, 0, 10, 10, None, None, None, None)?;
        let on = BOOL(1);
        DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4)?;
        let c = &k.c;
        let t = c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)?;
        let root = c.CreateContainerVisual()?;
        t.SetRoot(&root)?;
        // Sombra. La forma maciza solo sirve de máscara y nunca se dibuja: antes iba detrás del vidrio y asomaba como una franja negra.
        let shade = c.CreateSpriteVisual()?;
        let shape = c.CreateShapeVisual()?;
        let sh_geo = c.CreateRoundedRectangleGeometry()?;
        let sp = c.CreateSpriteShapeWithGeometry(&sh_geo)?;
        sp.SetFillBrush(&c.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 })?)?;
        shape.Shapes()?.Append(&sp)?;
        let surf = c.CreateVisualSurface()?;
        surf.SetSourceVisual(&shape)?;
        let mask = c.CreateSurfaceBrushWithSurface(&surf)?;
        mask.SetStretch(CompositionStretch::Fill)?;
        let ds = c.CreateDropShadow()?;
        ds.SetBlurRadius(24.0)?;
        ds.SetOpacity(0.78)?;
        ds.SetOffset(Vector3 { X: 0.0, Y: 8.0, Z: 0.0 })?;
        ds.SetColor(Color { A: 255, R: 0, G: 0, B: 0 })?;
        ds.SetMask(&mask)?;
        shade.SetShadow(&ds)?;
        root.Children()?.InsertAtTop(&shade)?;
        // Vidrio
        let body = c.CreateContainerVisual()?;
        let geo = c.CreateRoundedRectangleGeometry()?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
        let back = c.CreateSpriteVisual()?;
        back.SetBrush(&c.CreateHostBackdropBrush()?)?;
        let tint_brush = c.CreateColorBrush()?;
        let tint = c.CreateSpriteVisual()?;
        tint.SetBrush(&tint_brush)?;
        body.Children()?.InsertAtTop(&back)?;
        body.Children()?.InsertAtTop(&tint)?;
        root.Children()?.InsertAtTop(&body)?;
        Ok(Glass { hwnd, _t: t, root, body, back, tint, tint_brush, geo, sh_geo, shape, surf, shade })
    } }
    /// Tinte oscuro mezclado con el color dominante del fondo.
    pub fn tint(&self, c: Rgb) {
        let m = |v: f32, b: f32| ((b + v * 0.20) * 255.0) as u8;
        let _ = self.tint_brush.SetColor(Color { A: TINT.load(std::sync::atomic::Ordering::Relaxed), R: m(c[0], 0.035), G: m(c[1], 0.04), B: m(c[2], 0.06) });
    }
    /// Posición del panel dentro de la ventana de vidrio (píxeles físicos).
    pub fn panel(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let go = || -> Result<()> {
            let (sz, rr) = (Vector2 { X: w, Y: h }, Vector2 { X: r, Y: r });
            self.body.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            self.body.SetSize(sz)?;
            self.back.SetSize(sz)?;
            self.tint.SetSize(sz)?;
            self.geo.SetSize(sz)?;
            self.geo.SetCornerRadius(rr)?;
            let full = Vector2 { X: x + w + MARGIN as f32, Y: y + h + MARGIN as f32 };
            self.shade.SetSize(full)?;
            self.surf.SetSourceSize(full)?;
            self.shape.SetSize(full)?;
            self.sh_geo.SetOffset(Vector2 { X: x + 1.0, Y: y + 1.0 })?;
            self.sh_geo.SetSize(Vector2 { X: w - 2.0, Y: h - 2.0 })?;
            self.sh_geo.SetCornerRadius(rr)
        };
        let _ = go();
    }
    /// Sin sombra propia: para ir detrás de una ventana que ya tiene la suya.
    pub fn flat(&self) { let _ = self.shade.SetIsVisible(false); }
    pub fn opacity(&self, a: f32) { let _ = self.root.SetOpacity(a); }
}
impl Drop for Glass { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.hwnd); } } }
