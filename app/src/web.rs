//! One request out of this PC, through Windows' own client: its certificates, its proxy.

use std::ffi::c_void;
use windows::{
    core::{w, Result as Win, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::*,
};

/// Closed however we leave.
struct Handle(*mut c_void);

impl Handle {
    fn of(h: *mut c_void) -> Win<Self> {
        if h.is_null() { Err(windows::core::Error::from_thread()) } else { Ok(Handle(h)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// -> the status and the start of the answer. The address is a secret: it is in no message.
pub fn post(url: &str, kind: &str, body: &[u8]) -> Result<(u32, String), String> {
    send(url, Some((kind, body)), 4096).map(|(status, b)| (status, String::from_utf8_lossy(&b).into_owned())).map_err(says)
}

/// -> the status and the answer, up to a megabyte of it.
pub fn get(url: &str) -> Result<(u32, Vec<u8>), String> {
    send(url, None, 1 << 20).map_err(says)
}

fn says(e: windows::core::Error) -> String {
    // Windows keeps the words for these in a file of its own
    match e.code().0 as u32 & 0xffff {
        12002 => "it did not answer in time".into(),
        12007 => "there is no internet at the moment".into(),
        12029 | 12030 => "there is no connection to it".into(),
        12175 => "its certificate is not in order".into(),
        code => format!("error {code}"),
    }
}

/// `what`: its kind and itself, to be posted.
fn send(url: &str, what: Option<(&str, &[u8])>, most: usize) -> Win<(u32, Vec<u8>)> {
    let wide: Vec<u16> = url.encode_utf16().collect();
    let mut p = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwSchemeLength: 1, dwHostNameLength: 1, dwUrlPathLength: 1, dwExtraInfoLength: 1, ..Default::default() };
    unsafe {
        WinHttpCrackUrl(&wide, 0, &mut p)?;
        let part = |at: *mut u16, n: u32| if at.is_null() { HSTRING::new() } else { HSTRING::from_wide(std::slice::from_raw_parts(at, n as usize)) };
        // what follows the path (?thread_id=…) comes right after it
        let (host, path) = (part(p.lpszHostName.0, p.dwHostNameLength), part(p.lpszUrlPath.0, p.dwUrlPathLength + p.dwExtraInfoLength));
        let agent = HSTRING::from(concat!("VRGallery/", env!("CARGO_PKG_VERSION")));
        let session = Handle::of(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 60_000, 30_000)?;
        let there = Handle::of(WinHttpConnect(session.0, &host, p.nPort, 0))?;
        let flags = if p.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let ask = Handle::of(WinHttpOpenRequest(there.0, if what.is_some() { w!("POST") } else { w!("GET") }, &path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
        let (mut head, mut body): (Vec<u16>, &[u8]) = (Vec::new(), &[]);
        if let Some((kind, b)) = what {
            // a photo is not to be sent on to wherever an answer points
            WinHttpSetOption(Some(ask.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&WINHTTP_DISABLE_REDIRECTS.to_ne_bytes()))?;
            head.extend(format!("Content-Type: {kind}\r\n").encode_utf16());
            body = b;
        }
        WinHttpSendRequest(ask.0, what.map(|_| &*head), Some(body.as_ptr().cast()), body.len() as u32, body.len() as u32, 0)?;
        WinHttpReceiveResponse(ask.0, std::ptr::null_mut())?;
        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(ask.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&raw mut status).cast()), &mut len, std::ptr::null_mut())?;
        let (mut answer, mut part, mut n) = (Vec::new(), [0u8; 4096], 0u32);
        while answer.len() < most && WinHttpReadData(ask.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n).is_ok() && n > 0 {
            answer.extend_from_slice(&part[..n as usize]);
        }
        Ok((status, answer))
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    #[test]
    fn everything_arrives() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/hook/1?wait=true", l.local_addr().unwrap());
        let there = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut got = Vec::new();
            let mut b = [0; 65536];
            while !got.windows(4).any(|w| w == b"THE!") {
                let n = c.read(&mut b).unwrap();
                assert!(n > 0);
                got.extend_from_slice(&b[..n]);
            }
            c.write_all(b"HTTP/1.1 307 Elsewhere\r\nLocation: http://127.0.0.1:9/\r\nContent-Length: 4\r\nConnection: close\r\n\r\nnope").unwrap();
            got
        });
        let mut body = vec![7u8; 300_000];
        body.extend_from_slice(b"THE!");
        assert_eq!(super::post(&url, "x/y; boundary=z", &body).unwrap(), (307, "nope".into()), "and nobody is followed");
        let got = there.join().unwrap();
        let head = String::from_utf8_lossy(&got[..400]).into_owned();
        assert!(head.starts_with("POST /hook/1?wait=true HTTP/1.1\r\n") && head.contains("x/y; boundary=z") && head.contains("Content-Length: 300004"), "{head}");
        let e = super::post("http://127.0.0.1:9/secret", "x/y", b"").unwrap_err();
        assert_eq!(e, "there is no connection to it");

        // a long answer comes whole
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/latest", l.local_addr().unwrap());
        let there = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut b = [0; 4096];
            let n = c.read(&mut b).unwrap();
            c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 50000\r\nConnection: close\r\n\r\n").unwrap();
            c.write_all(&[b'x'; 50000]).unwrap();
            String::from_utf8_lossy(&b[..n]).into_owned()
        });
        assert_eq!(super::get(&url).unwrap(), (200, vec![b'x'; 50000]));
        assert!(there.join().unwrap().starts_with("GET /latest HTTP/1.1\r\n"));
    }
}
