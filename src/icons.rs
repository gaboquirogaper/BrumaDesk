//! Iconos y miniaturas en un proceso aparte. Windows carga ahí sus lectores de PDF, fotos y video,
//! y esa memoria se devuelve entera cuando el ayudante se cierra.
use crate::shell::Pixels;
use std::io::{Read, Result, Write};
use std::process::{Child, Command, Stdio};

const MAX: u32 = 4096;

fn num(r: &mut impl Read) -> Result<u32> { let mut b = [0; 4]; r.read_exact(&mut b)?; Ok(u32::from_le_bytes(b)) }
fn send(w: &mut impl Write, path: &str, size: i32, plain: bool) -> Result<()> {
    for v in [path.len() as u32, size as u32, plain as u32] { w.write_all(&v.to_le_bytes())? }
    w.write_all(path.as_bytes())?;
    w.flush()
}
fn receive(r: &mut impl Read) -> Result<Option<Pixels>> {
    let (w, h) = (num(r)?, num(r)?);
    if w == 0 || h == 0 { return Ok(None) }
    if w > MAX || h > MAX { return Err(std::io::ErrorKind::InvalidData.into()) }
    let mut px = vec![0; (w * h * 4) as usize];
    r.read_exact(&mut px)?;
    Ok(Some(Pixels { px, w, h }))
}
/// Lado del ayudante: responde pedidos hasta que Bruma cierra el canal.
pub fn serve(r: &mut impl Read, w: &mut impl Write, get: impl Fn(&str, i32, bool) -> Option<Pixels>) -> Result<()> {
    loop {
        let (n, size, plain) = (num(r)?, num(r)? as i32, num(r)? != 0);
        if n > 65536 { return Err(std::io::ErrorKind::InvalidData.into()) }
        let mut b = vec![0; n as usize];
        r.read_exact(&mut b)?;
        let p = get(&String::from_utf8_lossy(&b), size, plain).filter(|p| p.w <= MAX && p.h <= MAX);
        let (iw, ih) = p.as_ref().map_or((0, 0), |p| (p.w, p.h));
        for v in [iw, ih] { w.write_all(&v.to_le_bytes())? }
        if let Some(p) = p { w.write_all(&p.px)? }
        w.flush()?;
    }
}
pub fn helper() { let _ = serve(&mut std::io::stdin().lock(), &mut std::io::stdout().lock(), crate::picture::fetch); }

/// Lado de Bruma: abre el ayudante cuando hace falta.
#[derive(Default)]
pub struct Icons(Option<Child>);
impl Icons {
    pub fn active(&self) -> bool { self.0.is_some() }
    pub fn get(&mut self, path: &str, size: i32, plain: bool) -> Option<Pixels> {
        // Si un lector de Windows falla, solo cae el ayudante; el siguiente icono abre otro.
        let r = self.ask(path, size, plain);
        if r.is_err() { self.close() }
        r.ok().flatten()
    }
    fn ask(&mut self, path: &str, size: i32, plain: bool) -> Result<Option<Pixels>> {
        if self.0.is_none() { self.0 = Some(Command::new(std::env::current_exe()?).arg("--iconos").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?) }
        let c = self.0.as_mut().unwrap();
        let (Some(i), Some(o)) = (&mut c.stdin, &mut c.stdout) else { return Err(std::io::ErrorKind::BrokenPipe.into()) };
        send(i, path, size, plain)?;
        receive(o)
    }
    pub fn close(&mut self) { if let Some(mut c) = self.0.take() { let _ = c.kill(); let _ = c.wait(); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ida_y_vuelta_de_iconos() {
        let mut ask = vec![];
        send(&mut ask, r"C:\año\x.pdf", 72, true).unwrap();
        send(&mut ask, "nada", 10, false).unwrap();
        let mut out = vec![];
        let end = serve(&mut &ask[..], &mut out, |p, s, q| if p == r"C:\año\x.pdf" && s == 72 && q { Some(Pixels { px: vec![7; 24], w: 2, h: 3 }) } else { None });
        assert!(end.is_err()); // canal cerrado
        let r = &mut &out[..];
        let p = receive(r).unwrap().unwrap();
        assert_eq!((p.w, p.h, p.px), (2, 3, vec![7; 24]));
        assert!(receive(r).unwrap().is_none());
        assert!(receive(r).is_err());
    }
}
