//! Plain requests to a server that the person set up.
use crate::config::Profile;
use std::{io::Read, sync::{Arc, Once}, time::Duration};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

#[derive(Clone, Debug, PartialEq)]
pub enum Error { /** Couldn't get through at all. */ Offline(String), /** Wrong name or password, or banned. */ Denied(String), /** Got through, but no answer came in time. */ Late(String), /** The server answered, and said no. */ Refused(String) }
thread_local!(static PATIENCE: std::cell::Cell<u64> = const { std::cell::Cell::new(40) });
/// How many seconds requests from this thread wait for a whole answer.
pub fn patience(s: u64) { PATIENCE.with(|p| p.set(s)) }
impl std::fmt::Display for Error { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(match self { Error::Offline(s) | Error::Denied(s) | Error::Late(s) | Error::Refused(s) => s }) } }
pub type Res<T> = Result<T, Error>;
pub fn refused<T>(s: impl Into<String>) -> Res<T> { Err(Error::Refused(s.into())) }

#[allow(deprecated)] // rustls would rather have aws-lc, which needs a C toolchain on every platform.
pub fn agent(trust_all: bool, wait: u64, proxied: bool) -> ureq::Agent {
    static ONCE: Once = Once::new(); ONCE.call_once(|| { let _ = rustls::crypto::ring::default_provider().install_default(); });
    let tls = TlsConfig::builder().provider(TlsProvider::Rustls).root_certs(RootCerts::WebPki).disable_verification(trust_all).unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider())).build();
    let mut c = ureq::Agent::config_builder().http_status_as_error(false).tls_config(tls).timeout_connect(Some(Duration::from_secs(8))).timeout_global(Some(Duration::from_secs(wait)))
        .max_idle_connections(2).max_idle_connections_per_host(2).user_agent(concat!("RustyRemote/", env!("CARGO_PKG_VERSION")));
    // A home server is reached directly; only GitHub goes through a system proxy.
    if !proxied { c = c.proxy(None).max_redirects(0) }
    c.build().new_agent()
}

pub struct Http { agent: ureq::Agent, pub base: String, extra: Vec<(String, String)> }
pub struct Answer { pub status: u16, pub kind: String, pub name: String, pub cookie: String, pub session: String, pub rpc: String, pub body: Vec<u8> }
impl Answer { pub fn text(&self) -> String { String::from_utf8_lossy(&self.body).into_owned() } }

impl Http {
    pub fn new(p: &Profile) -> Self {
        let extra = p.headers.lines().filter_map(|l| l.split_once(':')).map(|(a, b)| (a.trim().to_string(), b.trim().to_string())).filter(|(a, _)| !a.is_empty()).collect();
        Http { agent: agent(p.trust_all, 40, false), base: p.address(), extra }
    }
    fn run(&self, r: ureq::http::Request<impl ureq::AsSendBody>) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> { let r = self.agent.configure_request(r).timeout_global(Some(Duration::from_secs(PATIENCE.with(|p| p.get())))).build(); self.agent.run(r) }
    pub fn send(&self, method: &str, path: &str, headers: &[(&str, &str)], kind: &str, body: Option<&[u8]>) -> Res<Answer> {
        let url = format!("{}{path}", self.base);
        let mut b = ureq::http::Request::builder().method(method).uri(&url);
        for (k, v) in self.extra.iter().map(|(a, b)| (a.as_str(), b.as_str())).chain(headers.iter().copied()) { b = b.header(k, v) }
        if body.is_some() { b = b.header("Content-Type", kind) }
        let bad = |e: ureq::http::Error| Error::Offline(format!("The address isn't right ({e})."));
        let r = match body { Some(x) => self.run(b.body(x).map_err(bad)?), None if method == "POST" => self.run(b.body(&b""[..]).map_err(bad)?), None => self.run(b.body(()).map_err(bad)?) };
        let mut r = r.map_err(|e| if matches!(e, ureq::Error::Timeout(ureq::Timeout::Connect | ureq::Timeout::Resolve)) { Error::Offline("The server can't be reached.".into()) } else if matches!(e, ureq::Error::Timeout(_)) { late() } else { Error::Offline(explain(&e)) })?;
        let h = |n: &str| r.headers().get(n).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let status = r.status().as_u16();
        if (300..400).contains(&status) && status != 304 { return Err(Error::Offline(format!("The server sends visitors on to {}. Use that address instead.", h("location")))) }
        let name = h("content-disposition").split(';').filter_map(|x| x.trim().strip_prefix("filename=")).next().unwrap_or("").trim_matches('"').to_string();
        let cookie = h("set-cookie").split(';').next().unwrap_or("").to_string();
        let mut a = Answer { status, kind: h("content-type"), name, cookie, session: h("x-transmission-session-id"), rpc: h("x-transmission-rpc-version"), body: vec![] };
        r.body_mut().as_reader().take(1 << 30).read_to_end(&mut a.body).map_err(|e| if e.to_string().contains("timeout") { late() } else { Error::Offline("The connection was lost halfway.".into()) })?;
        Ok(a)
    }
}
fn late() -> Error { Error::Late("The server took too long to answer.".into()) }
fn explain(e: &ureq::Error) -> String {
    let t = e.to_string(); let l = t.to_lowercase();
    if l.contains("certificate") || l.contains("unknownissuer") { "The server's certificate isn't trusted. If it's your own certificate, turn on “Trust any certificate” for this server.".into() }
    else if l.contains("invalidcontenttype") || l.contains("corrupt message") { "The server doesn't speak HTTPS on that port. Turn HTTPS off for this server.".into() }
    else if l.contains("network is unreachable") || l.contains("os error 101") || l.contains("os error 10051") { "This device isn't connected to a network.".into() }
    else if l.contains("no route") || l.contains("host is unreachable") || l.contains("host is down") { "The server can't be reached. It may be turned off, or on another network.".into() }
    else if l.contains("reset") || l.contains("closed") || l.contains("disconnected") || l.contains("unexpected end") || l.contains("broken pipe") || l.contains("aborted") { "The server closed the connection.".into() }
    else if matches!(e, ureq::Error::HostNotFound) || l.contains("dns") || l.contains("lookup") { "No server has that name.".into() }
    else if l.contains("refused") { "Nothing is listening at that address and port.".into() }
    else { format!("The server can't be reached ({t}).") }
}
pub fn encode(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for b in s.bytes() { if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { o.push(b as char) } else { o.push_str(&format!("%{b:02X}")) } }
    o
}
pub fn base64(d: &[u8]) -> String {
    const C: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for i in 0..4 { o.push(if i <= c.len() { C[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) } }
    o
}
pub fn unbase64(s: &str) -> Vec<u8> {
    let (mut o, mut n, mut k) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for b in s.bytes() { let v = match b { b'A'..=b'Z' => b - b'A', b'a'..=b'z' => b - b'a' + 26, b'0'..=b'9' => b - b'0' + 52, b'+' => 62, b'/' => 63, _ => continue }; n = n << 6 | v as u32; k += 6; if k >= 8 { k -= 8; o.push((n >> k) as u8) } }
    o
}
#[cfg(test)]
mod tests { use super::*; #[test] fn there_and_back() { for s in ["", "a", "ab", "abc", "abcd"] { assert_eq!(unbase64(&base64(s.as_bytes())), s.as_bytes()) } assert_eq!(base64(b"user:pass"), "dXNlcjpwYXNz"); assert_eq!(encode("a b&ü"), "a%20b%26%C3%BC"); } }
