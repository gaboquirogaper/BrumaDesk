//! Fotos, carátulas y páginas de PDF. Solo se usa en los procesos ayudantes: sus lectores nunca se cargan en Bruma.
use crate::shell::Pixels;
use windows::core::*;
use windows::Data::Pdf::*;
use windows::Media::Control::*;
use windows::Storage::Streams::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::WinRT::*;

/// Pedido especial al ayudante de iconos: la carátula de lo que suena.
pub const COVER: &str = "bruma:caratula";

unsafe fn factory() -> Result<IWICImagingFactory> { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
/// Giro que la cámara anotó en la foto.
unsafe fn turn(f: &IWICBitmapFrameDecode) -> WICBitmapTransformOptions {
    let go = || -> Result<u16> { let mut v = Default::default(); f.GetMetadataQueryReader()?.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut v)?; u16::try_from(&v) };
    match go().unwrap_or(1) { 3 => WICBitmapTransformRotate180, 6 => WICBitmapTransformRotate90, 8 => WICBitmapTransformRotate270, _ => WICBitmapTransformRotate0 }
}
/// Decodifica al tamaño justo (nunca agranda). `square` recorta el centro.
unsafe fn decode(s: &IStream, fit: (u32, u32), square: bool) -> Result<Pixels> {
    let f = factory()?;
    let fr = f.CreateDecoderFromStream(s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
    let turn = turn(&fr);
    let mut src: IWICBitmapSource = fr.cast()?;
    let (mut w, mut h) = (0, 0);
    src.GetSize(&mut w, &mut h)?;
    if square && w != h {
        let n = w.min(h);
        let c = f.CreateBitmapClipper()?;
        c.Initialize(&src, &WICRect { X: ((w - n) / 2) as i32, Y: ((h - n) / 2) as i32, Width: n as i32, Height: n as i32 })?;
        (src, w, h) = (c.cast()?, n, n);
    }
    let side = turn == WICBitmapTransformRotate90 || turn == WICBitmapTransformRotate270;
    let (mw, mh) = if side { (fit.1, fit.0) } else { fit };
    let k = (mw as f32 / w as f32).min(mh as f32 / h as f32).min(1.0);
    if k < 1.0 {
        (w, h) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
        let z = f.CreateBitmapScaler()?;
        z.Initialize(&src, w, h, WICBitmapInterpolationModeFant)?;
        src = z.cast()?;
    }
    let c = f.CreateFormatConverter()?;
    c.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    src = c.cast()?;
    if turn != WICBitmapTransformRotate0 {
        let b = f.CreateBitmapFromSource(&src, WICBitmapCacheOnLoad)?;
        let r = f.CreateBitmapFlipRotator()?;
        r.Initialize(&b, turn)?;
        src = r.cast()?;
        if side { (w, h) = (h, w) }
    }
    let mut px = vec![0; (w * h * 4) as usize];
    src.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
    Ok(Pixels { px, w, h })
}
unsafe fn file(path: &str) -> Result<IRandomAccessStream> { CreateRandomAccessStreamOnFile(&HSTRING::from(path), 0) }
/// Requiere un hilo MTA.
pub fn photo(path: &str, fit: (u32, u32)) -> Result<Pixels> { unsafe { decode(&CreateStreamOverRandomAccessStream(&file(path)?)?, fit, false) } }
/// Una página de un PDF y cuántas tiene. Requiere un hilo MTA.
pub fn page(path: &str, n: u32, fit: (u32, u32)) -> Result<(Pixels, u32)> { unsafe {
    let d = PdfDocument::LoadFromStreamAsync(&file(path)?)?.join()?;
    let total = d.PageCount()?;
    let p = d.GetPage(n.min(total.saturating_sub(1)))?;
    let z = p.Size()?;
    let k = (fit.0 as f32 / z.Width).min(fit.1 as f32 / z.Height);
    let o = PdfPageRenderOptions::new()?;
    o.SetDestinationWidth(((z.Width * k) as u32).max(1))?;
    o.SetDestinationHeight(((z.Height * k) as u32).max(1))?;
    let m = InMemoryRandomAccessStream::new()?;
    p.RenderWithOptionsToStreamAsync(&m, &o)?.join()?;
    m.Seek(0)?;
    Ok((decode(&CreateStreamOverRandomAccessStream(&m)?, fit, false)?, total))
} }
fn cover(size: u32) -> Result<Pixels> { unsafe {
    let s = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?.GetCurrentSession()?;
    let t = s.TryGetMediaPropertiesAsync()?.join()?.Thumbnail()?.OpenReadAsync()?.join()?;
    decode(&CreateStreamOverRandomAccessStream(&t)?, (size, size), true)
} }
/// Lo que responde el ayudante: carátulas y, para lo demás, iconos y miniaturas.
pub fn fetch(path: &str, size: i32, plain: bool) -> Option<Pixels> {
    if path != COVER { return crate::shell::icon(path, size, plain) }
    let size = size.clamp(16, 512) as u32;
    std::thread::spawn(move || unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); cover(size).ok() }).join().ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Archivos propios en BRUMA_FOTO y BRUMA_PDF. `cargo test imagen_ -- --ignored`
    #[test]
    #[ignore]
    fn imagen_y_pdf() { unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let p = photo(&std::env::var("BRUMA_FOTO").unwrap(), (800, 400)).unwrap();
        assert!(p.w <= 800 && p.h <= 400 && p.px.len() == (p.w * p.h * 4) as usize);
        let (q, n) = page(&std::env::var("BRUMA_PDF").unwrap(), 1, (600, 600)).unwrap();
        println!("foto {}x{}, pdf {}x{} de {n}", p.w, p.h, q.w, q.h);
        assert!(n >= 1 && q.w.max(q.h) >= 598);
        assert!(photo("C:\\no-existe.jpg", (10, 10)).is_err());
        println!("carátula {:?}", cover(200).map(|c| (c.w, c.h)));
    } }
}
