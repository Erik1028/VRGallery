//! A small web server: as much HTTP/1.1 as a phone's browser on the home network and tools on this
//! PC need. Who may ask for what is up to the handler.

use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    thread::JoinHandle,
    time::Duration,
};

const MOST_HEAD: u64 = 16 << 10;
const MOST_BODY: usize = 64 << 10;
/// Connections at a time; a phone's browser opens six.
const MOST_OPEN: usize = 128;

#[derive(Default, Debug)]
pub struct Request {
    pub method: String,
    pub path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub ip: Option<IpAddr>,
}

impl Request {
    pub fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|h| h.0.eq_ignore_ascii_case(name)).map_or("", |h| &h.1)
    }
    /// A query argument, "" when it is not there.
    pub fn arg(&self, name: &str) -> &str {
        self.query.iter().find(|q| q.0 == name).map_or("", |q| &q.1)
    }
    pub fn has(&self, name: &str) -> bool {
        self.query.iter().any(|q| q.0 == name)
    }
}

pub type Writes = Box<dyn FnOnce(&mut dyn Write) -> io::Result<()> + Send>;

pub enum Body {
    Bytes(Vec<u8>),
    /// From where the file stands, that many bytes.
    File(File, u64),
    /// Of a length nobody knows yet: it ends when the connection does.
    Stream(Writes),
}

pub struct Reply {
    pub code: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Body,
}

impl Reply {
    pub fn new(code: u16, kind: &str, body: Body) -> Self {
        Reply { code, headers: vec![("Content-Type", kind.to_owned())], body }
    }
    pub fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

type Handler = Arc<dyn Fn(&Request) -> Reply + Send + Sync>;

/// Listens until it is dropped.
pub struct Server {
    pub port: u16,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl Server {
    pub fn start(ip: IpAddr, port: u16, handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> io::Result<Server> {
        let listener = TcpListener::bind(SocketAddr::new(ip, port))?;
        let port = listener.local_addr()?.port();
        let (stop, handler): (_, Handler) = (Arc::new(AtomicBool::new(false)), Arc::new(handler));
        let stopped = stop.clone();
        let accept = std::thread::spawn(move || {
            let open = Arc::new(AtomicUsize::new(0));
            for s in listener.incoming() {
                if stopped.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(s) = s else {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                if open.load(Ordering::SeqCst) >= MOST_OPEN {
                    continue; // dropped, and with it closed
                }
                open.fetch_add(1, Ordering::SeqCst);
                let (open, handler, stopped) = (open.clone(), handler.clone(), stopped.clone());
                std::thread::spawn(move || {
                    let _ = catch_unwind(AssertUnwindSafe(|| talk(s, &handler, &stopped)));
                    open.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        Ok(Server { port, stop, accept: Some(accept) })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // one last visitor, so the listening thread wakes up and sees it
        let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), Duration::from_millis(500));
        if let Some(t) = self.accept.take() {
            let _ = t.join();
        }
    }
}

/// One connection, request after request.
fn talk(s: TcpStream, handler: &Handler, stopped: &AtomicBool) -> io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(20)))?;
    s.set_write_timeout(Some(Duration::from_secs(30)))?;
    s.set_nodelay(true)?;
    let ip = s.peer_addr()?.ip();
    let mut out = s.try_clone()?;
    let mut from = BufReader::new(s);
    loop {
        let (request, code) = match read(&mut from, &mut out)? {
            Some(x) => x,
            None => return Ok(()),
        };
        if stopped.load(Ordering::SeqCst) {
            return Ok(());
        }
        if code != 0 {
            send(&mut out, Reply::new(code, "text/plain", Body::Bytes(Vec::new())), false, true)?;
            // what is still on its way is read, or the answer would be lost with the connection
            io::copy(&mut from.take(1 << 20), &mut io::sink())?;
            return Ok(());
        }
        let request = Request { ip: Some(ip), ..request };
        let reply = catch_unwind(AssertUnwindSafe(|| handler(&request)))
            .unwrap_or_else(|_| Reply::new(500, "application/json", Body::Bytes(br#"{"error":"failed"}"#.to_vec())));
        let last = request.header("Connection").eq_ignore_ascii_case("close") || matches!(reply.body, Body::Stream(_));
        send(&mut out, reply, request.method == "HEAD", last)?;
        if last {
            return Ok(());
        }
    }
}

/// -> a request; or a code when it is not one we take; or None when the other side is done
fn read(from: &mut BufReader<TcpStream>, out: &mut TcpStream) -> io::Result<Option<(Request, u16)>> {
    let mut r = Request::default();
    let mut left = MOST_HEAD;
    let mut line = || -> io::Result<Option<String>> {
        let mut b = Vec::new();
        let n = from.by_ref().take(left).read_until(b'\n', &mut b)?;
        left -= n as u64;
        if b.last() != Some(&b'\n') {
            return Ok(None); // closed, or a head that does not end
        }
        Ok(Some(String::from_utf8_lossy(&b).trim_end_matches(['\r', '\n']).to_owned()))
    };
    let Some(first) = line()? else { return Ok(None) };
    let mut words = first.split(' ');
    let (method, target, version) = (words.next().unwrap_or(""), words.next().unwrap_or(""), words.next().unwrap_or(""));
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Ok(Some((r, 400)));
    }
    r.method = method.to_owned();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    r.path = plain(path, false);
    r.query = query.split('&').filter(|q| !q.is_empty()).map(|q| q.split_once('=').unwrap_or((q, ""))).map(|(k, v)| (plain(k, true), plain(v, true))).collect();
    loop {
        let Some(l) = line()? else { return Ok(Some((r, 431))) };
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            r.headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    if version == "HTTP/1.0" {
        r.headers.insert(0, ("Connection".into(), "close".into()));
    }
    if !r.header("Transfer-Encoding").is_empty() {
        return Ok(Some((r, 501)));
    }
    let long = match r.header("Content-Length") {
        "" => 0,
        n => match n.parse::<usize>() {
            Ok(n) if n <= MOST_BODY => n,
            _ => return Ok(Some((r, 413))),
        },
    };
    if long > 0 && r.header("Expect").eq_ignore_ascii_case("100-continue") {
        out.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
    }
    r.body = vec![0; long];
    from.read_exact(&mut r.body)?;
    if !matches!(r.method.as_str(), "GET" | "HEAD" | "POST") {
        return Ok(Some((r, 501)));
    }
    Ok(Some((r, 0)))
}

fn send(out: &mut TcpStream, r: Reply, only_head: bool, last: bool) -> io::Result<()> {
    let why = match r.code {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        206 => "Partial Content",
        302 => "Found",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        _ => "Error",
    };
    let mut head = format!("HTTP/1.1 {} {why}\r\nServer: VRGallery\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n", r.code);
    for (k, v) in &r.headers {
        // a line break in a value would be the end of it, and the start of another header
        let v: String = v.chars().filter(|c| !c.is_control()).collect();
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    match &r.body {
        Body::Bytes(b) => head.push_str(&format!("Content-Length: {}\r\n", b.len())),
        Body::File(_, n) => head.push_str(&format!("Content-Length: {n}\r\n")),
        Body::Stream(_) => {}
    }
    if last {
        head.push_str("Connection: close\r\n");
    }
    head.push_str("\r\n");
    let mut first = head.into_bytes();
    match r.body {
        _ if only_head => out.write_all(&first),
        Body::Bytes(b) => {
            first.extend(b);
            out.write_all(&first)
        }
        Body::File(f, n) => {
            out.write_all(&first)?;
            // the length was promised: a file that got shorter ends the connection
            if io::copy(&mut f.take(n), out)? == n { Ok(()) } else { Err(io::ErrorKind::UnexpectedEof.into()) }
        }
        Body::Stream(write) => {
            out.write_all(&first)?;
            write(out)
        }
    }
}

/// %C3%A1 -> á
fn plain(s: &str, plus: bool) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match b[i] {
            b'%' if i + 2 < b.len() => match (hex(b[i + 1]), hex(b[i + 2])) {
                (Some(x), Some(y)) => {
                    out.push((x * 16 + y) as u8);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            b'+' if plus => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// á -> %C3%A1, for a file name in a header.
pub fn escaped(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Two keys, compared in the same time wherever they differ.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// A key nobody can guess: 24 letters and digits, `-` and `_`.
pub fn new_key() -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).expect("Windows gives random numbers");
    b.iter().map(|x| LETTERS[usize::from(x & 63)] as char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(port: u16, text: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(text.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn requests_come_in_and_stop() {
        let home = IpAddr::from(Ipv4Addr::LOCALHOST);
        let echo = |r: &Request| {
            assert!(r.path != "/panic");
            Reply::new(200, "text/plain", Body::Bytes(format!("{} {} [{}] {}", r.method, r.path, r.arg("q"), r.body.len()).into_bytes())).with("X-Odd", "a\r\nSet-Cookie: b")
        };
        let s = Server::start(home, 0, echo).unwrap();
        let port = s.port;
        // two on one connection
        let out = ask(port, "GET /%C3%A1?q=a+b%26 HTTP/1.1\r\n\r\nPOST /x HTTP/1.1\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc");
        assert!(out.contains("GET /á [a b&] 0HTTP/1.1 200 OK") && out.ends_with("POST /x [] 3"), "{out}");
        assert!(out.contains("X-Odd: aSet-Cookie: b\r\n"), "no header of someone else's making");
        assert!(ask(port, "HEAD / HTTP/1.0\r\n\r\n").ends_with("Connection: close\r\n\r\n"));
        for (bad, code) in [
            ("hello\r\n\r\n", "400"),
            ("DELETE / HTTP/1.1\r\n\r\n", "501"),
            ("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n", "501"),
            ("POST / HTTP/1.1\r\nContent-Length: 70000\r\n\r\n", "413"),
            ("POST / HTTP/1.1\r\nContent-Length: -1\r\n\r\n", "413"),
            (&format!("GET / HTTP/1.1\r\nA: {}\r\n\r\n", "x".repeat(20000)), "431"),
            ("GET /panic HTTP/1.1\r\nConnection: close\r\n\r\n", "500"),
        ] {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(bad.as_bytes()).unwrap();
            let mut got = [0; 12];
            s.read_exact(&mut got).unwrap();
            assert_eq!(&got[9..], code.as_bytes(), "{}", &bad[..bad.len().min(60)]);
        }
        drop(s);
        assert!(Server::start(home, port, echo).is_ok(), "the port is free again");
    }

    #[test]
    fn keys() {
        let (a, b) = (new_key(), new_key());
        assert!(a.len() == 24 && a != b && same(&a, &a.clone()) && !same(&a, &b) && !same(&a, ""));
        assert_eq!(escaped("Őszi kép.png"), "%C5%90szi%20k%C3%A9p.png");
    }
}
