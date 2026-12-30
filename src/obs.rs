//! Salida para OBS: servidor HTTP mínimo, solo en `127.0.0.1`, para usar como *Browser Source*.
//!
//! - `GET /` devuelve una página que muestra el overlay y lo actualiza ~30 veces por segundo.
//! - `GET /frame.png` devuelve el último fotograma (PNG con transparencia: copia visual exacta del
//!   overlay, imágenes y vídeo incluidos).
//!
//! Seguridad: escucha solo en la interfaz de bucle local (no es accesible desde la red), solo
//! responde a `GET`, rechaza peticiones cuyo `Host` no sea local (evita que una página web use el
//! servidor mediante *DNS rebinding*) y no lee ningún archivo del disco.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

const PAGE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>KPS Counter</title>
<style>html,body{margin:0;background:transparent;overflow:hidden}
img{display:block;width:100vw;height:100vh;object-fit:contain}</style></head>
<body><img id="f" alt=""><script>
const img=document.getElementById('f');let last=null;
async function loop(){
 try{const r=await fetch('/frame.png?t='+Date.now(),{cache:'no-store'});
  if(r.ok){const u=URL.createObjectURL(await r.blob());
   img.onload=()=>{if(last)URL.revokeObjectURL(last);last=u;};img.src=u;}}catch(e){}
 setTimeout(loop,33);}
loop();
</script></body></html>
"#;

#[derive(Default)]
struct Latest {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    seq: u64,
    png: Option<(u64, Arc<Vec<u8>>)>,
}

pub struct Server {
    latest: Arc<Mutex<Latest>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    pub port: u16,
}

impl Server {
    pub fn start(port: u16) -> std::io::Result<Server> {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        let latest = Arc::new(Mutex::new(Latest::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (l2, s2) = (latest.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("kps-obs".into())
            .spawn(move || {
                while !s2.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let l3 = l2.clone();
                            // Una conexión por hilo corto: una petición lenta no bloquea el resto.
                            let _ = std::thread::Builder::new()
                                .name("kps-obs-conn".into())
                                .spawn(move || serve(stream, &l3));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(15));
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(100)),
                    }
                }
            })?;
        Ok(Server {
            latest,
            stop,
            thread: Some(thread),
            port,
        })
    }

    /// Nuevo fotograma (RGBA).
    pub fn publish(&self, width: u32, height: u32, rgba: Vec<u8>) {
        if let Ok(mut l) = self.latest.lock() {
            l.width = width;
            l.height = height;
            l.rgba = rgba;
            l.seq += 1;
        }
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// `true` si la cabecera `Host` es local (o falta, como en una petición HTTP/1.0 directa).
fn host_is_local(request: &str) -> bool {
    for line in request.lines().skip(1) {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("host") {
                let host = value.trim();
                let host = host
                    .rsplit_once(':')
                    .filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit()))
                    .map_or(host, |(h, _)| h);
                return matches!(host, "127.0.0.1" | "localhost" | "[::1]");
            }
        }
    }
    true
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn serve(mut stream: TcpStream, latest: &Mutex<Latest>) {
    // En Windows la conexión hereda el modo no bloqueante del socket de escucha: sin esto, una
    // petición que tarda un instante en llegar se cortaría sin respuesta.
    if stream.set_nonblocking(false).is_err() {
        return;
    }
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
        if buf.len() > 8192 {
            respond(
                &mut stream,
                "431 Request Header Fields Too Large",
                "text/plain",
                b"",
            );
            return;
        }
    }
    let request = String::from_utf8_lossy(&buf);
    let mut first = request.lines().next().unwrap_or("").split_whitespace();
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    if method != "GET" {
        respond(&mut stream, "405 Method Not Allowed", "text/plain", b"");
        return;
    }
    if !host_is_local(&request) {
        respond(&mut stream, "403 Forbidden", "text/plain", b"");
        return;
    }
    let path = target.split('?').next().unwrap_or("");
    match path {
        "/" | "/index.html" => respond(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            PAGE.as_bytes(),
        ),
        "/frame.png" => {
            let png = {
                let Ok(mut l) = latest.lock() else { return };
                if l.width == 0 || l.height == 0 {
                    None
                } else {
                    match &l.png {
                        Some((seq, png)) if *seq == l.seq => Some(png.clone()),
                        _ => {
                            let png =
                                Arc::new(kps_core::png::encode_rgba(l.width, l.height, &l.rgba));
                            l.png = Some((l.seq, png.clone()));
                            Some(png)
                        }
                    }
                }
            };
            match png {
                Some(png) => respond(&mut stream, "200 OK", "image/png", &png),
                None => respond(&mut stream, "503 Service Unavailable", "text/plain", b""),
            }
        }
        _ => respond(&mut stream, "404 Not Found", "text/plain", b""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_hosts_are_accepted() {
        assert!(host_is_local("GET / HTTP/1.1\r\nHost: 127.0.0.1:7317\r\n"));
        assert!(host_is_local("GET / HTTP/1.1\r\nhost: localhost\r\n"));
        assert!(host_is_local("GET / HTTP/1.0\r\n"));
        assert!(!host_is_local(
            "GET / HTTP/1.1\r\nHost: evil.example:7317\r\n"
        ));
        assert!(!host_is_local(
            "GET / HTTP/1.1\r\nHost: 127.0.0.1.evil.example\r\n"
        ));
    }

    #[test]
    fn serves_the_page_and_the_latest_frame_on_localhost_only() {
        let server = (40000..40100)
            .find_map(|p| Server::start(p).ok())
            .expect("puerto libre");
        let get = |path: &str, host: &str| -> Vec<u8> {
            let mut s = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
            write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
            let mut out = Vec::new();
            s.read_to_end(&mut out).unwrap();
            out
        };
        let local = format!("127.0.0.1:{}", server.port);
        let page = String::from_utf8(get("/", &local)).unwrap();
        assert!(page.starts_with("HTTP/1.1 200 OK"));
        assert!(page.contains("/frame.png"));
        assert!(String::from_utf8_lossy(&get("/frame.png", &local)).starts_with("HTTP/1.1 503"));
        server.publish(1, 1, vec![1, 2, 3, 0]);
        let png = get("/frame.png", &local);
        let at = png.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        assert_eq!(&png[at..at + 8], b"\x89PNG\r\n\x1a\n");
        assert!(String::from_utf8_lossy(&get("/", "attacker.example")).starts_with("HTTP/1.1 403"));
        assert!(String::from_utf8_lossy(&get("/secret", &local)).starts_with("HTTP/1.1 404"));
    }

    /// El navegador puede conectar un instante antes de enviar la petición: hay que esperarla.
    #[test]
    fn a_request_that_arrives_late_is_answered() {
        let server = (40100..40200)
            .find_map(|p| Server::start(p).ok())
            .expect("puerto libre");
        let mut s = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        write!(s, "GET / HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        assert!(out.starts_with(b"HTTP/1.1 200 OK"));
    }
}
