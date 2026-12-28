//! Servers and settings, kept in one JSON file in the app's own folder.
use crate::model::Kind;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile { pub id: u64, pub name: String, pub kind: Kind, pub host: String, pub port: u16, pub https: bool, pub path: String, pub user: String, pub pass: String, pub api_key: String, pub trust_all: bool, /** Extra request headers, one "Name: value" per line. */ pub headers: String }
impl Default for Profile {
    fn default() -> Self { Profile { id: 0, name: String::new(), kind: Kind::Qbittorrent, host: String::new(), port: 8080, https: false, path: String::new(), user: String::new(), pass: String::new(), api_key: String::new(), trust_all: false, headers: String::new() } }
}
impl Profile {
    pub fn title(&self) -> &str { if self.name.trim().is_empty() { if self.host.is_empty() { self.kind.name() } else { &self.host } } else { &self.name } }
    pub fn address(&self) -> String {
        let h = self.host.trim(); let h = if h.contains(':') && !h.starts_with('[') { format!("[{h}]") } else { h.to_string() };
        let p = self.path.trim().trim_matches('/'); let p = if p.is_empty() { String::new() } else { format!("/{p}") };
        format!("{}://{h}:{}{p}", if self.https { "https" } else { "http" }, self.port)
    }
    /// People paste whole addresses into the host box. Takes one apart.
    pub fn tidy(&mut self) {
        let mut h = self.host.trim().to_string();
        let scheme = if let Some(r) = h.strip_prefix("https://") { h = r.into(); self.https = true; true } else if let Some(r) = h.strip_prefix("http://") { h = r.into(); self.https = false; true } else { false };
        if let Some((a, b)) = h.clone().split_once('/') { h = a.into(); let b = b.split(['?', '#']).next().unwrap_or("").trim_matches('/'); let b = b.trim_end_matches("transmission/web").trim_end_matches("transmission/rpc").trim_matches('/'); if !b.is_empty() { self.path = b.into() } }
        let port = if h.starts_with('[') { h.rsplit_once("]:").map(|(a, b)| (format!("{a}]"), b.to_string())) } else if h.matches(':').count() == 1 { h.split_once(':').map(|(a, b)| (a.to_string(), b.to_string())) } else { None };
        if let Some((a, p)) = port { if let Ok(n) = p.parse() { h = a; self.port = n } } else if scheme { self.port = if self.https { 443 } else { 80 } }
        self.host = h.trim_matches(['[', ']']).into();
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub profiles: Vec<Profile>, pub active: u64, /** 0 like the system, 1 day, 2 night. */ pub theme: i32,
    /** Seconds between refreshes. */ pub every: u64, pub sort: i32, pub reverse: bool,
    /** 0 standard, 1 compact, 2 cards, 3 detailed, 4 classic, 5 table. */ pub layout: i32, /** Which set of colours. */ pub palette: i32, /** The panel at the side of a wide window is open. */ pub side: bool, /** The accent colour tells the kind of server. */ pub by_server: bool,
    /** Looking for updates by itself is off until someone turns it on. */ pub auto_update: bool, pub untested: bool, pub last_check: i64,
    pub width: f32, pub height: f32,
}
impl Default for Settings { fn default() -> Self { Settings { profiles: vec![], active: 0, theme: 0, every: 2, sort: 0, reverse: false, layout: 0, palette: 0, side: true, by_server: true, auto_update: false, untested: true, last_check: 0, width: 1180., height: 760. } } }
impl Settings {
    pub fn active(&self) -> Option<&Profile> { self.profiles.iter().find(|p| p.id == self.active).or(self.profiles.first()) }
    fn file(dir: &Path) -> PathBuf { dir.join("settings.json") }
    pub fn load(dir: &Path) -> Self {
        let Ok(b) = std::fs::read(Self::file(dir)) else { return Self::default() };
        match serde_json::from_slice::<Settings>(&b) {
            Ok(mut s) => { for p in &mut s.profiles { p.pass = unseal(&p.pass); p.api_key = unseal(&p.api_key) } s.every = s.every.clamp(1, 300); s }
            // Keep what couldn't be read, so nothing is lost by starting again.
            Err(_) => { let _ = std::fs::rename(Self::file(dir), dir.join("settings.unreadable.json")); Self::default() }
        }
    }
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let mut s = self.clone(); for p in &mut s.profiles { p.pass = seal(&p.pass); p.api_key = seal(&p.api_key) }
        std::fs::create_dir_all(dir)?; let t = dir.join("settings.new"); let b = serde_json::to_vec_pretty(&s)?;
        {
            let mut o = std::fs::OpenOptions::new(); o.write(true).create(true).truncate(true);
            #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
            use std::io::Write; let mut f = o.open(&t)?; f.write_all(&b)?; f.sync_all()?;
        }
        std::fs::rename(t, Self::file(dir))
    }
}

/// On Windows passwords are locked to the person's Windows account. Elsewhere the file itself is readable only by its owner.
#[cfg(windows)]
fn seal(s: &str) -> String { if s.is_empty() { return String::new() } dpapi(s.as_bytes(), true).map_or_else(|| s.to_string(), |b| format!("dpapi:{}", crate::http::base64(&b))) }
#[cfg(windows)]
fn unseal(s: &str) -> String { match s.strip_prefix("dpapi:") { Some(b) => dpapi(&crate::http::unbase64(b), false).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default(), None => s.into() } }
#[cfg(windows)]
fn dpapi(d: &[u8], lock: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let i = CRYPT_INTEGER_BLOB { cbData: d.len() as u32, pbData: d.as_ptr() as *mut u8 }; let mut o = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: both blobs outlive the call, and Windows hands back memory that is copied and then freed once.
    unsafe {
        let ok = if lock { CryptProtectData(&i, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 1, &mut o) } else { CryptUnprotectData(&i, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 1, &mut o) };
        if ok == 0 { return None }
        let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec(); LocalFree(o.pbData as _); Some(v)
    }
}
#[cfg(not(windows))]
fn seal(s: &str) -> String { s.into() }
#[cfg(not(windows))]
fn unseal(s: &str) -> String { s.into() }

#[cfg(test)]
mod tests {
    use super::*;
    fn t(h: &str) -> (String, u16, bool, String) { let mut p = Profile { host: h.into(), ..Default::default() }; p.tidy(); (p.host, p.port, p.https, p.path) }
    #[test] fn takes_addresses_apart() {
        assert_eq!(t("nas"), ("nas".into(), 8080, false, "".into())); assert_eq!(t("nas:9091"), ("nas".into(), 9091, false, "".into()));
        assert_eq!(t("https://x.org/qbt/"), ("x.org".into(), 443, true, "qbt".into())); assert_eq!(t("http://10.0.0.2:9091/transmission/web/"), ("10.0.0.2".into(), 9091, false, "".into()));
        assert_eq!(t("https://x.org/a/transmission/web/"), ("x.org".into(), 443, true, "a".into())); assert_eq!(t("http://[fe80::1]:81"), ("fe80::1".into(), 81, false, "".into()));
        let mut p = Profile { host: "fe80::1".into(), ..Default::default() }; p.tidy(); assert_eq!(p.address(), "http://[fe80::1]:8080");
    }
    #[test] fn survives_a_round_trip() {
        let d = std::env::temp_dir().join(format!("rr-cfg-{}", std::process::id())); let mut s = Settings::default(); s.profiles.push(Profile { id: 4, pass: "pä ss".into(), ..Default::default() }); s.save(&d).unwrap(); assert_eq!(Settings::load(&d), s);
        std::fs::write(d.join("settings.json"), "nonsense").unwrap(); assert_eq!(Settings::load(&d), Settings::default()); assert!(d.join("settings.unreadable.json").exists()); let _ = std::fs::remove_dir_all(d);
    }
}
