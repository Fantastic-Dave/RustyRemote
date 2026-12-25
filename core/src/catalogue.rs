//! Every call both servers offer, so the API page can offer them all.
use crate::model::Kind;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask { Text, Lines, Yes, Int, Float, Torrents, One, List, Numbers, File, Choice(&'static str) }
#[derive(Clone, Debug)]
pub struct Param { pub name: &'static str, pub ask: Ask, pub must: bool }
#[derive(Clone, Debug)]
pub struct Call { pub name: &'static str, pub method: &'static str, pub params: Vec<Param>, pub about: &'static str }
impl Call {
    pub fn group(&self) -> &'static str { self.name.split_once('/').map_or_else(|| match self.name.split('_').next().unwrap_or("") { "torrent" => "torrent", "session" => "session", "queue" => "queue", "group" => "group", _ => "other" }, |x| x.0) }
    pub fn posts(&self) -> bool { self.method.starts_with("POST") }
    pub fn gives_file(&self) -> bool { self.method.ends_with('F') }
    /// Worth asking "are you sure?" about.
    pub fn risky(&self) -> bool { let n = self.name; ["shutdown", "session_close", "delete", "remove", "uninstall", "rotateAPIKey", "setPreferences", "session_set", "setCookies"].iter().any(|w| n.contains(w)) }
}
fn params(s: &'static str) -> Vec<Param> {
    s.split(',').filter(|x| !x.is_empty()).map(|x| {
        let (name, k) = x.split_once(':').expect("name:kind"); let (k, must) = k.strip_suffix('*').map_or((k, false), |k| (k, true));
        let ask = match k { "s" => Ask::Text, "t" => Ask::Lines, "b" => Ask::Yes, "i" => Ask::Int, "f" => Ask::Float, "H" | "I" => Ask::Torrents, "h" => Ask::One, "A" => Ask::List, "N" => Ask::Numbers, "F" => Ask::File, k => Ask::Choice(k.strip_prefix('=').expect("a known kind")) };
        Param { name, ask, must }
    }).collect()
}
pub fn calls(k: Kind) -> Vec<Call> {
    let t = match k { Kind::Qbittorrent => include_str!("qbittorrent.api"), Kind::Transmission => include_str!("transmission.api") };
    t.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).map(|l| {
        let mut p = l.split('|'); let name = p.next().unwrap(); let method = if k == Kind::Qbittorrent { p.next().unwrap() } else { "POST" };
        Call { name, method, params: params(p.next().unwrap()), about: p.next().unwrap() }
    }).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn nothing_is_missing() {
        let have: Vec<_> = calls(Kind::Qbittorrent).iter().map(|c| c.name).collect();
        let miss: Vec<_> = include_str!("../tests/qbittorrent-actions.txt").lines().filter(|l| !have.contains(l)).collect(); assert!(miss.is_empty(), "missing: {miss:?}");
        for h in &have { assert!(include_str!("../tests/qbittorrent-actions.txt").lines().any(|l| l == *h), "{h} doesn't exist"); }
        assert_eq!(calls(Kind::Transmission).len(), 24);
    }
}
