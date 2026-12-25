//! One face for both kinds of server.
use crate::{catalogue::{Ask, Call}, config::Profile, http::{Res, refused}, model::*, qbit::Qbit, trans::Trans};
use serde_json::{Map, Value, json};
use std::sync::Mutex;

pub enum Api { Q(Qbit), T(Trans) }
pub struct Client { pub profile: Profile, pub api: Api, pub store: Mutex<Store>, polling: Mutex<()> }
macro_rules! both { ($me:expr, $x:ident => $e:expr) => { match &$me.api { Api::Q($x) => $e, Api::T($x) => $e } } }
impl Client {
    pub fn new(p: &Profile) -> Self { Client { profile: p.clone(), api: match p.kind { Kind::Qbittorrent => Api::Q(Qbit::new(p)), Kind::Transmission => Api::T(Trans::new(p)) }, store: Default::default(), polling: Default::default() } }
    pub fn kind(&self) -> Kind { self.profile.kind }
    pub fn login(&self) -> Res<()> { both!(self, x => x.login()) }
    pub fn version(&self) -> String { both!(self, x => x.version()) }
    /// Asks for news, one at a time: two answers crossing each other could leave old numbers behind.
    pub fn poll(&self) -> Res<()> {
        let _one = self.polling.lock().unwrap_or_else(|e| e.into_inner());
        // The first list may be long and the server's disk asleep. After that, silence means something's wrong.
        crate::http::patience(if self.store.lock().unwrap().rev == 0 { 90 } else { 20 }); both!(self, x => x.poll(&self.store))
    }
    pub fn afresh(&self) { both!(self, x => x.afresh()) }
    pub fn act(&self, ids: &[Text], a: &Act) -> Res<()> { both!(self, x => x.act(ids, a, &self.store)) }
    pub fn add(&self, a: &Add) -> Res<usize> { both!(self, x => x.add(a)) }
    pub fn info(&self, id: &str) -> Res<Vec<(String, String)>> { both!(self, x => x.info(id)) }
    pub fn files(&self, id: &str) -> Res<Vec<File>> { both!(self, x => x.files(id)) }
    pub fn trackers(&self, id: &str) -> Res<Vec<Tracker>> { both!(self, x => x.trackers(id)) }
    pub fn peers(&self, id: &str) -> Res<Vec<Peer>> { both!(self, x => x.peers(id)) }
    pub fn seeds(&self, id: &str) -> Res<Vec<String>> { both!(self, x => x.seeds(id)) }
    pub fn pieces(&self, id: &str) -> Res<Vec<u8>> { both!(self, x => x.pieces(id)) }
    pub fn magnet(&self, id: &str) -> Res<String> { both!(self, x => x.magnet(id)) }
    /// qBittorrent only.
    pub fn q(&self) -> Res<&Qbit> { match &self.api { Api::Q(q) => Ok(q), _ => refused("Only qBittorrent can do that.") } }
    /// Transmission only.
    pub fn t(&self) -> Res<&Trans> { match &self.api { Api::T(t) => Ok(t), _ => refused("Only Transmission can do that.") } }

    pub fn slow(&self, on: bool) -> Res<()> {
        match &self.api {
            Api::Q(q) => { let now = q.ask("GET", "transfer/speedLimitsMode", &[], &[])?.text().trim() == "1"; if now != on { q.post("transfer/toggleSpeedLimitsMode", &[])? } Ok(()) }
            Api::T(t) => { t.afresh(); t.ask("session_set", json!({"alt_speed_enabled": on})).map(|_| ()) }
        }
    }
    /// Normal down and up, then slow down and up, in bytes a second. 0 is none.
    pub fn limits(&self) -> Res<[i64; 4]> {
        match &self.api {
            Api::Q(q) => { let v = q.get("app/preferences", &[])?; let n = |k: &str| v[k].as_i64().unwrap_or(0).max(0); Ok([n("dl_limit"), n("up_limit"), n("alt_dl_limit"), n("alt_up_limit")]) }
            Api::T(t) => { let v = t.ask("session_get", json!({}))?; let n = |k: &str| v[k].as_f64().unwrap_or(0.) as i64 * 1000; let l = |k: &str| if v[format!("{k}_enabled")] == true { n(k) } else { 0 }; Ok([l("speed_limit_down"), l("speed_limit_up"), n("alt_speed_down"), n("alt_speed_up")]) }
        }
    }
    pub fn set_limits(&self, l: [i64; 4]) -> Res<()> {
        match &self.api {
            Api::Q(q) => q.post("app/setPreferences", &[("json", &json!({"dl_limit": l[0], "up_limit": l[1], "alt_dl_limit": l[2], "alt_up_limit": l[3]}).to_string())]),
            Api::T(t) => { let k = |n: i64| if n > 0 { (n / 1000).max(1) } else { 0 }; let mut v = json!({"speed_limit_down_enabled": l[0] > 0, "speed_limit_up_enabled": l[1] > 0, "alt_speed_down": k(l[2]), "alt_speed_up": k(l[3])}); if l[0] > 0 { v["speed_limit_down"] = k(l[0]).into() } if l[1] > 0 { v["speed_limit_up"] = k(l[1]).into() } t.afresh(); t.ask("session_set", v).map(|_| ()) }
        }
    }
    pub fn settings(&self) -> Res<Map<String, Value>> { let v = match &self.api { Api::Q(q) => q.get("app/preferences", &[])?, Api::T(t) => t.ask("session_get", json!({}))? }; match v { Value::Object(m) => Ok(m), _ => refused("The settings couldn't be read.") } }
    pub fn change(&self, m: &Map<String, Value>) -> Res<()> { match &self.api { Api::Q(q) => q.post("app/setPreferences", &[("json", &serde_json::to_string(m).unwrap())]), Api::T(t) => { t.afresh(); t.ask("session_set", Value::Object(m.clone())).map(|_| ()) } } }
    pub fn free(&self, path: &str) -> Res<i64> { match &self.api { Api::Q(q) => q.ask("GET", "app/getFreeSpaceAtPath", &[("path", path)], &[]).map(|a| a.text().trim().parse().unwrap_or(0)), Api::T(t) => t.ask("free_space", json!({"path": path})).map(|v| v["size_bytes"].as_i64().unwrap_or(0)) } }
    pub fn shut_down(&self) -> Res<()> { match &self.api { Api::Q(q) => q.post("app/shutdown", &[]), Api::T(t) => t.ask("session_close", json!({})).map(|_| ()) } }

    /// Any call from the catalogue, or any other. Empty values are left out.
    pub fn call(&self, c: &Call, values: &[(String, String)], file: Option<(String, Vec<u8>)>) -> Res<Reply> {
        for p in &c.params { let has = values.iter().any(|v| v.0 == p.name && !v.1.trim().is_empty()) || (p.ask == Ask::File && file.is_some()); if p.must && !has && !matches!(p.ask, Ask::Text | Ask::Lines) { return refused(format!("Fill in “{}” first.", p.name)) } }
        match &self.api {
            Api::Q(q) => {
                let p: Vec<(&str, &str)> = c.params.iter().filter(|p| p.ask != Ask::File).filter_map(|p| values.iter().find(|v| v.0 == p.name).map(|v| (p, v.1.as_str())).or((p.must).then_some((p, "")))).filter(|(p, v)| p.must || !v.is_empty()).map(|(p, v)| (p.name, v)).collect();
                let f: Vec<(&str, &str, &[u8])> = file.iter().map(|(n, d)| (c.params.iter().find(|p| p.ask == Ask::File).map_or("file", |p| p.name), n.as_str(), d.as_slice())).collect();
                let a = q.ask(if c.posts() { "POST" } else { "GET" }, c.name, &p, &f)?;
                if c.gives_file() { return Ok(Reply::File { name: if a.name.is_empty() { format!("{}.bin", c.name.replace('/', "-")) } else { a.name.replace(['/', '\\'], "-") }, data: a.body }) }
                let t = a.text(); Ok(Reply::Text(if t.trim().is_empty() { "Done. There was nothing to report.".into() } else { pretty(&t) }))
            }
            Api::T(t) => {
                let mut m = Map::new();
                for p in &c.params {
                    if p.ask == Ask::File { if let Some(f) = &file { m.insert(p.name.into(), crate::http::base64(&f.1).into()); } continue }
                    let Some(v) = values.iter().find(|v| v.0 == p.name).map(|v| v.1.trim()).filter(|v| !v.is_empty()) else { continue };
                    if p.name == "json" { let Ok(Value::Object(o)) = serde_json::from_str(v) else { return refused("That isn't a JSON object.") }; m.extend(o); continue }
                    let bad = || crate::http::Error::Refused(format!("“{}” should be a number.", p.name)); let split = || v.split([',', '|']).map(|x| x.trim()).filter(|x| !x.is_empty());
                    m.insert(p.name.into(), match p.ask { Ask::Yes => (v == "true").into(), Ask::Int => v.parse::<i64>().map_err(|_| bad())?.into(), Ask::Float => v.parse::<f64>().map_err(|_| bad())?.into(), Ask::Torrents | Ask::One if v == "recently_active" => v.into(), Ask::Torrents | Ask::One => split().map(|x| x.parse::<i64>().map_or_else(|_| Value::from(x), Value::from)).collect(), Ask::List => split().map(Value::from).collect(), Ask::Numbers => split().map(|x| x.parse::<i64>().map(Value::from).map_err(|_| bad())).collect::<Result<_, _>>()?, _ => v.into() });
                }
                let v = t.ask(c.name, Value::Object(m))?; t.afresh();
                Ok(Reply::Text(if v.as_object().is_none_or(|o| o.is_empty()) { "Done. There was nothing to report.".into() } else { serde_json::to_string_pretty(&v).unwrap() }))
            }
        }
    }
    /// A call the catalogue doesn't have: `text` is form fields or JSON, one way or the other.
    pub fn raw(&self, method: &str, path: &str, text: &str) -> Res<Reply> {
        match &self.api {
            Api::Q(q) => { let p: Vec<(&str, &str)> = text.lines().filter_map(|l| l.split_once('=')).map(|(a, b)| (a.trim(), b)).collect(); let t = q.ask(method, path.trim().trim_start_matches('/').trim_start_matches("api/v2/"), &p, &[])?.text(); Ok(Reply::Text(if t.trim().is_empty() { "Done. There was nothing to report.".into() } else { pretty(&t) })) }
            Api::T(t) => { let v = if text.trim().is_empty() { json!({}) } else { serde_json::from_str(text).map_err(|e| crate::http::Error::Refused(format!("That isn't valid JSON ({e}).")))? }; Ok(Reply::Text(serde_json::to_string_pretty(&t.ask(path.trim(), v)?).unwrap())) }
        }
    }
}
fn pretty(t: &str) -> String { if !t.trim_start().starts_with(['{', '[']) { return t.into() } serde_json::from_str::<Value>(t).ok().and_then(|v| serde_json::to_string_pretty(&v).ok()).unwrap_or(t.into()) }
