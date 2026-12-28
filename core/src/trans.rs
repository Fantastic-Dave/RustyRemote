//! Transmission's RPC. Everything here uses the names of version 4.1; older servers (2.80 on) get their own spelling.
use crate::{config::Profile, fmt, http::{Error, Http, Res, base64, refused}, model::*, qbit::host};
use serde_json::{Map, Value, json, value::RawValue};
use std::{cell::Cell, collections::BTreeMap, sync::{Mutex, atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}}};

pub struct Trans { http: Http, at: String, auth: String, session: Mutex<String>, modern: AtomicBool, rpc: AtomicU32, version: Mutex<String>, turn: AtomicU32, fields: Mutex<(String, i64)> }

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
fn i(v: &Value, k: &str) -> i64 { num(&v[k]) }
fn num(v: &Value) -> i64 { v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).unwrap_or(0) }
fn u(v: &Value, k: &str) -> u64 { i(v, k).max(0) as u64 }
fn f(v: &Value, k: &str) -> f64 { v[k].as_f64().unwrap_or(0.) }
fn yes(v: &Value) -> bool { v.as_bool().unwrap_or_else(|| num(v) != 0) }

const LIVE: &str = "id hash_string name status error error_string percent_done metadata_percent_complete recheck_progress size_when_done left_until_done downloaded_ever uploaded_ever upload_ratio rate_download rate_upload eta done_date activity_date peers_sending_to_us peers_getting_from_us queue_position";
const REST: &str = " added_date download_dir labels trackers is_private download_limit download_limited upload_limit upload_limited bandwidth_priority";

fn camel(k: &str) -> String { let mut o = String::new(); let mut up = false; for c in k.chars() { if c == '_' { up = true } else if up { o.extend(c.to_uppercase()); up = false } else { o.push(c) } } o }
/// The name a server older than 4.1 knows a parameter by.
fn old(method: &str, k: &str) -> String {
    let dash = || k.replace('_', "-");
    match (method, k) {
        (_, "cache_size_mib") => "cache-size-mb".into(), ("torrent_get" | "torrent_set", "peer_limit" | "file_count" | "primary_mime_type" | "files_wanted" | "files_unwanted" | "priority_high" | "priority_low" | "priority_normal") => dash(),
        ("torrent_get" | "torrent_set", _) | (_, "bandwidth_priority" | "seed_ratio_limit" | "seed_ratio_limited" | "honors_session_limits") => camel(k), (_, "ip_protocol" | "sequential_download" | "sequential_download_from_piece") => k.into(), _ => dash(),
    }
}
/// And back again, whichever of the old styles it was.
pub fn modern_name(k: &str) -> String {
    let c: Vec<char> = k.chars().collect(); let mut o = String::with_capacity(k.len() + 4);
    for (n, x) in c.iter().enumerate() {
        if *x == '-' || *x == ' ' { o.push('_') } else if x.is_uppercase() { if n > 0 && c[n - 1] != '-' && (!c[n - 1].is_uppercase() || c.get(n + 1).is_some_and(|y| y.is_lowercase())) { o.push('_') } o.extend(x.to_lowercase()) } else { o.push(*x) }
    }
    if o == "cache_size_mb" { "cache_size_mib".into() } else { o }
}
fn modernise(v: Value) -> Value {
    match v { Value::Object(m) => Value::Object(m.into_iter().map(|(k, v)| { let k = modern_name(&k); let v = if k == "encryption" && v == "tolerated" { "allowed".into() } else { modernise(v) }; (k, v) }).collect()), Value::Array(a) => Value::Array(a.into_iter().map(modernise).collect()), v => v }
}

impl Trans {
    pub fn new(p: &Profile) -> Self {
        let path = p.path.trim().trim_matches('/'); let mut q = p.clone(); let at = if path.ends_with("rpc") { q.path = String::new(); format!("/{path}") } else { "/transmission/rpc".into() };
        Trans { http: Http::new(&q), at, auth: if p.user.is_empty() && p.pass.is_empty() { String::new() } else { format!("Basic {}", base64(format!("{}:{}", p.user, p.pass).as_bytes())) }, session: Default::default(), modern: AtomicBool::new(false), rpc: AtomicU32::new(0), version: Default::default(), turn: AtomicU32::new(0), fields: Default::default() }
    }
    pub fn rpc(&self) -> u32 { self.rpc.load(Relaxed) }
    pub fn version(&self) -> String { self.version.lock().unwrap().clone() }
    pub fn login(&self) -> Res<()> {
        let v = self.ask("session_get", json!({}))?; let n = i(&v, "rpc_version") as u32;
        if n == 0 && s(&v, "version").is_empty() { return Err(Error::Offline("Whatever answers at that address isn't Transmission.".into())) }
        self.rpc.store(if n == 0 { 18 } else { n }, Relaxed); *self.version.lock().unwrap() = s(&v, "version").split(' ').next().unwrap_or("").into();
        *self.fields.lock().unwrap() = (s(&v, "download_dir").into(), 0); self.turn.store(0, Relaxed); Ok(())
    }
    /// One call, in and out with modern names.
    pub fn ask(&self, method: &str, p: Value) -> Res<Value> {
        let (body, modern) = self.send(method, &p)?; let v: Value = serde_json::from_slice(&body).map_err(|_| Error::Offline("Whatever answers at that address isn't Transmission.".into()))?; drop(body);
        if modern {
            let e = &v["error"]; if e.is_object() { let more = s(&e["data"], "error_string"); return refused(if more.is_empty() { s(e, "message").to_string() } else { more.to_string() }) }
            let Value::Object(mut m) = v else { return refused("Transmission's answer couldn't be read.") }; return Ok(m.remove("result").unwrap_or(Value::Null))
        }
        let r = s(&v, "result"); if r != "success" { return refused(if r.is_empty() { "Whatever answers at that address isn't Transmission." } else { r }) }
        let Value::Object(mut m) = v else { return Ok(Value::Null) }; Ok(modernise(m.remove("arguments").unwrap_or(Value::Null)))
    }
    /// The answer as it came, and whether it's in the modern shape.
    fn send(&self, method: &str, p: &Value) -> Res<(Vec<u8>, bool)> {
        for _ in 0..3 {
            let modern = self.modern.load(Relaxed); let body = self.shape(method, p, modern); let ses = self.session.lock().unwrap().clone();
            let mut h: Vec<(&str, &str)> = vec![]; if !ses.is_empty() { h.push(("X-Transmission-Session-Id", &ses)) } if !self.auth.is_empty() { h.push(("Authorization", &self.auth)) }
            let a = self.http.send("POST", &self.at, &h, "application/json", Some(&body))?;
            match a.status {
                409 if !a.session.is_empty() => { *self.session.lock().unwrap() = a.session; self.modern.store(a.rpc.split('.').next().and_then(|x| x.parse::<u32>().ok()).is_some_and(|x| x >= 6), Relaxed); continue }
                200 => (), 401 => return Err(Error::Denied(if self.auth.is_empty() { "Transmission wants a user name and password." } else { "Wrong user name or password." }.into())),
                403 => return Err(Error::Denied("Transmission doesn't let this device in. Add its address to rpc-whitelist in Transmission's settings, or check for too many wrong passwords.".into())),
                421 => return Err(Error::Denied("Transmission doesn't accept that host name. Use its IP address, or add the name to rpc-host-whitelist.".into())),
                404 => return Err(Error::Offline("There's no Transmission at that address.".into())), c => return Err(Error::Offline(format!("Transmission answered with error {c}."))),
            }
            return Ok((a.body, modern))
        }
        Err(Error::Offline("Transmission keeps asking for a new session.".into()))
    }
    fn shape(&self, method: &str, p: &Value, modern: bool) -> Vec<u8> {
        if modern { return serde_json::to_vec(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": p})).unwrap() }
        let mut m = Map::new();
        for (k, v) in p.as_object().into_iter().flatten() {
            let v = if k == "ids" && v == "recently_active" { "recently-active".into() } else if k == "encryption" && v == "allowed" { "tolerated".into() }
                else if k == "fields" { Value::Array(v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(|x| old(method, x).into()).collect()) } else { v.clone() };
            m.insert(old(method, k), v);
        }
        serde_json::to_vec(&json!({"method": method.replace('_', "-"), "arguments": m})).unwrap()
    }
    fn ready(&self) -> Res<()> { if self.rpc() == 0 { self.login() } else { Ok(()) } }
    pub fn afresh(&self) { self.turn.store(0, Relaxed) }

    pub fn poll(&self, st: &Mutex<Store>) -> Res<()> {
        self.ready()?; let turn = self.turn.fetch_add(1, Relaxed); let full = turn % 150 == 0; let table = self.rpc() >= 16;
        let names = if full { format!("{LIVE}{REST}") } else { LIVE.into() }; let names: Vec<&str> = names.split(' ').collect();
        let mut q = json!({"fields": names}); if !full { q["ids"] = "recently_active".into() } if table { q["format"] = "table".into() }
        let (body, modern) = self.send("torrent_get", &q).inspect_err(|_| self.afresh())?;
        // Torrents are read one at a time from the answer as it came. Thousands of them at once would take many times the memory.
        let bad = |_| Error::Refused("Transmission's answer couldn't be read.".into()); let mut top: BTreeMap<&str, &RawValue> = serde_json::from_slice(&body).map_err(bad)?; let inner = top.remove(if modern { "result" } else { "arguments" });
        let Some(inner) = inner else { self.afresh(); let e: Value = top.get("error").or(top.get("result")).and_then(|x| serde_json::from_str(x.get()).ok()).unwrap_or_default(); return refused(e.as_str().or(e["message"].as_str()).unwrap_or("Transmission's answer couldn't be read.")) };
        let mut inner: BTreeMap<&str, &RawValue> = serde_json::from_str(inner.get()).map_err(bad)?; let rows: Vec<&RawValue> = inner.remove("torrents").and_then(|t| serde_json::from_str(t.get()).ok()).unwrap_or_default(); let removed: Vec<Value> = inner.remove("removed").and_then(|t| serde_json::from_str(t.get()).ok()).unwrap_or_default();
        let stats = self.ask("session_stats", json!({}))?; let slow = turn % 5 == 0; let ses = if slow { Some(self.ask("session_get", if table { json!({"fields": ["alt_speed_enabled", "speed_limit_down", "speed_limit_down_enabled", "speed_limit_up", "speed_limit_up_enabled", "alt_speed_down", "alt_speed_up", "download_dir", "download_queue_enabled"]}) } else { json!({}) })?) } else { None };
        let free = if slow { self.ask("free_space", json!({"path": s(ses.as_ref().unwrap(), "download_dir")})).ok().map(|x| i(&x, "size_bytes")) } else { None };
        let mut g = st.lock().unwrap(); g.begin(); let mut strange = false;
        let keys: Vec<String> = if table { rows.first().and_then(|r| serde_json::from_str::<Vec<&str>>(r.get()).ok()).into_iter().flatten().map(modern_name).collect() } else { vec![] };
        // Fields are asked for in the same order each time, so remember where each question found its answer.
        let found: Vec<Cell<usize>> = vec![Cell::new(usize::MAX); 64]; let turn = Cell::new(0);
        for r in rows.iter().skip(table as usize) {
            let Ok(r) = serde_json::from_str::<Value>(r.get()) else { continue }; let r = if table || modern { r } else { modernise(r) }; turn.set(0);
            let at = |k: &str| -> &Value { if !table { return &r[k] } let n = turn.replace(turn.get() + 1); let c = found.get(n); let i = c.map(|c| c.get()).filter(|i| keys.get(*i).is_some_and(|x| x == k)).or_else(|| { let i = keys.iter().position(|x| x == k)?; if let Some(c) = c { c.set(i) } Some(i) }); i.and_then(|i| r.get(i)).unwrap_or(&Value::Null) };
            let Some(id) = at("hash_string").as_str() else { continue };
            if !full && g.get(id).is_none() { strange = true }
            g.put(id, |t, k| fill(t, &at, k, full));
        }
        if full { g.drop_absent(); let mut l: Vec<String> = g.torrents.iter().flat_map(|t| t.tags.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect::<Vec<_>>()).collect(); l.sort(); l.dedup(); if l != g.tags { g.tags = l; g.rev = g.rev.wrapping_add(1) } }
        for n in removed.iter().map(num) { if let Some(id) = g.torrents.iter().find(|t| t.number == n).map(|t| t.id.clone()) { g.remove(&id) } }
        let mut t = g.totals.clone(); let (now, ever) = (&stats["current_stats"], &stats["cumulative_stats"]);
        t.dl = u(&stats, "download_speed"); t.ul = u(&stats, "upload_speed"); t.session_dl = u(now, "downloaded_bytes"); t.session_ul = u(now, "uploaded_bytes"); t.ever_dl = u(ever, "downloaded_bytes"); t.ever_ul = u(ever, "uploaded_bytes"); t.version = self.version(); t.connection = "connected".into();
        if let Some(x) = &ses { t.slow = yes(&x["alt_speed_enabled"]); t.queueing = true; let l = |on: &str, v: &str| if yes(&x[on]) { i(x, v) * 1000 } else { 0 }; (t.dl_limit, t.ul_limit) = if t.slow { (i(x, "alt_speed_down") * 1000, i(x, "alt_speed_up") * 1000) } else { (l("speed_limit_down_enabled", "speed_limit_down"), l("speed_limit_up_enabled", "speed_limit_up")) } }
        if let Some(n) = free { t.free = n } g.set_totals(t);
        // Something new, or something gone that the short list didn't mention: look at everything next time.
        if strange || (i(&stats, "torrent_count") as usize) != g.torrents.len() { self.afresh() }
        Ok(())
    }

    fn set(&self, ids: &[Text], mut p: Value) -> Res<()> { p["ids"] = json!(ids); self.ask("torrent_set", p).map(|_| ()) }
    fn one(&self, id: &str, fields: Value) -> Res<Value> { self.ready()?; let mut v = self.ask("torrent_get", json!({"ids": [id], "fields": fields}))?; let t = v["torrents"][0].take(); if t.is_null() { refused("Transmission no longer has that torrent.") } else { Ok(t) } }
    fn relist(&self, id: &str, f: impl FnOnce(String) -> String) -> Res<()> { let now = s(&self.one(id, json!(["tracker_list"]))?, "tracker_list").to_string(); self.set(&[id.into()], json!({"tracker_list": f(now)})) }
    fn tracker_number(&self, id: &str, url: &str) -> Res<i64> { self.trackers(id)?.iter().find(|t| t.url == url).map(|t| t.number).ok_or(Error::Refused("That tracker is already gone.".into())) }
    pub fn act(&self, ids: &[Text], a: &Act, st: &Mutex<Store>) -> Res<()> {
        // To Transmission no torrents means every torrent.
        if ids.is_empty() { return Ok(()) } self.ready()?;
        let m = |n: &str| self.ask(n, json!({"ids": ids})).map(|_| ()); let first = &ids[0]; let lists = self.rpc() >= 17;
        let r = match a {
            Act::Start | Act::ForceStart(false) => m("torrent_start"), Act::ForceStart(true) => m("torrent_start_now"), Act::Stop => m("torrent_stop"), Act::Recheck => m("torrent_verify"), Act::Announce => m("torrent_reannounce"),
            Act::Delete { files } => self.ask("torrent_remove", json!({"ids": ids, "delete_local_data": files})).map(|_| ()),
            Act::QueueTop => m("queue_move_top"), Act::QueueUp => m("queue_move_up"), Act::QueueDown => m("queue_move_down"), Act::QueueBottom => m("queue_move_bottom"),
            Act::Location { path, relocate } => self.ask("torrent_set_location", json!({"ids": ids, "location": path, "move": relocate})).map(|_| ()),
            Act::Rename(n) => { let was = st.lock().unwrap().get(first).map(|t| t.name.to_string()).unwrap_or_default(); self.ask("torrent_rename_path", json!({"ids": [first], "path": was, "name": n})).map(|_| ()) }
            Act::Tags(t) => self.set(ids, json!({"labels": t})),
            // Labels can only be set all at once, so torrents that end up with the same ones go together.
            Act::Tag(t, on) => { let mut by: std::collections::BTreeMap<Vec<String>, Vec<Text>> = Default::default(); { let s = st.lock().unwrap(); for i in ids { let Some(x) = s.get(i) else { continue }; let mut v: Vec<String> = x.tags.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty() && !t.split(',').any(|t| t.trim() == x)).collect(); if *on { v.extend(t.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty())) } by.entry(v).or_default().push(i.clone()) } } by.into_iter().try_for_each(|(v, i)| { self.set(&i, json!({"labels": v}))?; let mut s = st.lock().unwrap(); for i in &i { s.put(i, |t, text| set(&mut t.tags, text(&v.join(", ")))); } Ok(()) }) }
            Act::DownLimit(n) => self.set(ids, if *n > 0 { json!({"download_limited": true, "download_limit": (n / 1000).max(1)}) } else { json!({"download_limited": false}) }), Act::UpLimit(n) => self.set(ids, if *n > 0 { json!({"upload_limited": true, "upload_limit": (n / 1000).max(1)}) } else { json!({"upload_limited": false}) }),
            Act::Share { ratio, idle, .. } => { let mut p = json!({"seed_ratio_mode": match ratio { None => 0, Some(r) if *r >= 0. => 1, _ => 2 }, "seed_idle_mode": match idle { None => 0, Some(r) if *r >= 0 => 1, _ => 2 }}); if let Some(r) = ratio.filter(|r| *r >= 0.) { p["seed_ratio_limit"] = r.into() } if let Some(r) = idle.filter(|r| *r >= 0) { p["seed_idle_limit"] = r.into() } self.set(ids, p) }
            Act::Sequential(on) if self.rpc() >= 18 => self.set(ids, json!({"sequential_download": on})), Act::Sequential(_) => refused("Downloading in order needs Transmission 4.1 or later."),
            Act::AddTrackers(t) => { for id in ids { if lists { self.relist(id, |l| format!("{}\n\n{}", l.trim_end(), t.trim()))? } else { self.set(&[id.clone()], json!({"tracker_add": t.lines().map(|x| x.trim()).filter(|x| !x.is_empty()).collect::<Vec<_>>()}))? } } Ok(()) }
            Act::RemoveTracker(t) => if lists { self.relist(first, |l| l.lines().filter(|x| x.trim() != t).collect::<Vec<_>>().join("\n")) } else { let n = self.tracker_number(first, t)?; self.set(&[first.clone()], json!({"tracker_remove": [n]})) },
            Act::EditTracker { from, to } => if lists { self.relist(first, |l| l.lines().map(|x| if x.trim() == from { to } else { x }).collect::<Vec<_>>().join("\n")) } else { let n = self.tracker_number(first, from)?; self.set(&[first.clone()], json!({"tracker_replace": [n, to]})) },
            Act::FilePriority { files, .. } if files.is_empty() => Ok(()),
            Act::FilePriority { files, to } => self.set(&[first.clone()], match to { Want::Skip => json!({"files_unwanted": files}), Want::Low => json!({"files_wanted": files, "priority_low": files}), Want::Normal => json!({"files_wanted": files, "priority_normal": files}), _ => json!({"files_wanted": files, "priority_high": files}) }),
            Act::RenamePath { from, to, .. } => self.ask("torrent_rename_path", json!({"ids": [first], "path": from, "name": to.rsplit('/').next().unwrap_or(to)})).map(|_| ()),
            Act::Priority(n) => self.set(ids, json!({"bandwidth_priority": n})), Act::Group(g) => self.set(ids, json!({"group": g})), Act::PeerLimit(n) => self.set(ids, json!({"peer_limit": n})), Act::HonourLimits(on) => self.set(ids, json!({"honors_session_limits": on})),
            Act::Comment(_) | Act::Category(_) | Act::FirstLast(_) | Act::SuperSeed(_) | Act::Auto(_) | Act::AddPeers(_) | Act::AddSeed(_) | Act::RemoveSeed(_) => refused("Transmission has no such setting."),
        };
        // The short list leaves out folders, labels and limits.
        if matches!(a, Act::Location { .. } | Act::Rename(_) | Act::Tags(_) | Act::Tag(..) | Act::DownLimit(_) | Act::UpLimit(_) | Act::Priority(_) | Act::AddTrackers(_) | Act::RemoveTracker(_) | Act::EditTracker { .. }) { self.afresh() }
        r
    }

    pub fn add(&self, a: &Add) -> Res<usize> {
        self.ready()?; let mut n = 0; let mut twice = 0;
        let jobs = a.links.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).map(|l| ("filename", l.to_string())).chain(a.files.iter().map(|f| ("metainfo", base64(&f.1))));
        for (k, v) in jobs {
            let mut p = json!({"paused": a.stopped}); p[k] = v.into(); if !a.path.is_empty() { p["download_dir"] = a.path.as_str().into() } if !a.cookies.is_empty() { p["cookies"] = a.cookies.as_str().into() }
            if a.peer_limit > 0 { p["peer_limit"] = a.peer_limit.into() } if a.priority != 0 { p["bandwidth_priority"] = a.priority.into() } if !a.unwanted.is_empty() && a.files.len() == 1 { p["files_unwanted"] = json!(a.unwanted) }
            if self.rpc() >= 17 && !a.tags.is_empty() { p["labels"] = json!(a.tags) } if self.rpc() >= 18 && a.sequential { p["sequential_download"] = true.into() }
            let r = self.ask("torrent_add", p)?; let Some(id) = r["torrent_added"]["hash_string"].as_str().map(Text::from) else { twice += 1; continue }; n += 1; let ids = [id];
            if a.dl_limit > 0 { self.act(&ids, &Act::DownLimit(a.dl_limit), &Mutex::default())? } if a.ul_limit > 0 { self.act(&ids, &Act::UpLimit(a.ul_limit), &Mutex::default())? } if a.top { self.act(&ids, &Act::QueueTop, &Mutex::default())? }
            if self.rpc() < 17 && !a.tags.is_empty() { self.act(&ids, &Act::Tags(a.tags.clone()), &Mutex::default())? }
        }
        self.afresh(); if n == 0 && twice > 0 { return refused("Transmission already has it.") } Ok(n)
    }

    pub fn info(&self, id: &str) -> Res<Vec<(String, String)>> {
        let mut want: Vec<&str> = "download_dir total_size piece_count piece_size downloaded_ever uploaded_ever corrupt_ever upload_ratio download_limit download_limited upload_limit upload_limited honors_session_limits peers_connected peers_sending_to_us peers_getting_from_us peer_limit webseeds_sending_to_us seconds_downloading seconds_seeding added_date done_date activity_date date_created creator comment hash_string is_private bandwidth_priority seed_ratio_mode seed_ratio_limit seed_idle_mode seed_idle_limit have_valid have_unchecked desired_available peers_from".split(' ').collect();
        self.ready()?; if self.rpc() >= 17 { want.push("group") } if self.rpc() >= 18 { want.push("sequential_download") }
        let v = self.one(id, json!(want))?; let d = |k: &str| fmt::date(i(&v, k)); let by = |k: &str| fmt::bytes(u(&v, k)); let l = |on: &str, k: &str| fmt::limit(if yes(&v[on]) { i(&v, k) * 1000 } else { 0 });
        let from = v["peers_from"].as_object().map(|m| m.iter().filter(|x| num(x.1) > 0).map(|(k, n)| format!("{} {}", num(n), match k.as_str() { "from_cache" => "remembered", "from_dht" => "DHT", "from_incoming" => "came to us", "from_lpd" => "local network", "from_ltep" => "LTEP", "from_pex" => "PeX", "from_tracker" => "trackers", k => k.trim_start_matches("from_") })).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        let o = vec![
            ("Saved in", s(&v, "download_dir").to_string()), ("Size", format!("{} ({} pieces of {})", by("total_size"), i(&v, "piece_count"), by("piece_size"))), ("Checked and here", by("have_valid")), ("Not checked yet", if i(&v, "have_unchecked") > 0 { by("have_unchecked") } else { String::new() }), ("Still to be found with peers", if i(&v, "desired_available") > 0 { by("desired_available") } else { String::new() }),
            ("Downloaded", by("downloaded_ever")), ("Uploaded", by("uploaded_ever")), ("Corrupt", by("corrupt_ever")), ("Ratio", ratio(f(&v, "upload_ratio") as f32)), ("Limits", format!("↓ {}  ↑ {}", l("download_limited", "download_limit"), l("upload_limited", "upload_limit"))), ("Follows global limits", if yes(&v["honors_session_limits"]) { "Yes" } else { "No" }.into()),
            ("Bandwidth group", s(&v, "group").into()), ("Priority", ["Low", "Normal", "High"][(i(&v, "bandwidth_priority").clamp(-1, 1) + 1) as usize].into()), ("In order", if v["sequential_download"].is_null() { "" } else if yes(&v["sequential_download"]) { "Yes" } else { "No" }.into()),
            ("Stop at ratio", match i(&v, "seed_ratio_mode") { 1 => format!("{:.2}", f(&v, "seed_ratio_limit")), 2 => "Never".into(), _ => "As the server is set".into() }), ("Stop when idle", match i(&v, "seed_idle_mode") { 1 => format!("After {} minutes", i(&v, "seed_idle_limit")), 2 => "Never".into(), _ => "As the server is set".into() }),
            ("Peers", format!("{} of {} ({} sending, {} receiving)", i(&v, "peers_connected"), i(&v, "peer_limit"), i(&v, "peers_sending_to_us"), i(&v, "peers_getting_from_us"))), ("Peers found through", from), ("Web seeds sending", i(&v, "webseeds_sending_to_us").to_string()),
            ("Downloading for", fmt::span(i(&v, "seconds_downloading"))), ("Seeding for", fmt::span(i(&v, "seconds_seeding"))), ("Added", d("added_date")), ("Finished", d("done_date")), ("Last active", d("activity_date")), ("Made on", d("date_created")), ("Made by", s(&v, "creator").into()), ("Comment", s(&v, "comment").into()),
            ("Private", if yes(&v["is_private"]) { "Yes" } else { "No" }.into()), ("Hash", s(&v, "hash_string").into()),
        ];
        Ok(o.into_iter().filter(|x| !x.1.trim().is_empty()).map(|(a, b)| (a.into(), b)).collect())
    }
    pub fn files(&self, id: &str) -> Res<Vec<File>> {
        let v = self.one(id, json!(["files", "file_stats"]))?; let st = &v["file_stats"];
        Ok(v["files"].as_array().into_iter().flatten().enumerate().map(|(n, x)| { let size = u(x, "length"); File { index: n, name: s(x, "name").into(), size, progress: if size == 0 { 1. } else { u(x, "bytes_completed") as f32 / size as f32 }, want: if !yes(&st[n]["wanted"]) { Want::Skip } else { match i(&st[n], "priority") { -1 => Want::Low, 1 => Want::High, _ => Want::Normal } } } }).collect())
    }
    pub fn trackers(&self, id: &str) -> Res<Vec<Tracker>> {
        let v = self.one(id, json!(["tracker_stats"]))?; let now = fmt::now();
        Ok(v["tracker_stats"].as_array().into_iter().flatten().map(|x| { let (tried, ok) = (yes(&x["has_announced"]), yes(&x["last_announce_succeeded"])); let next = i(x, "next_announce_time"); Tracker { url: s(x, "announce").into(), tier: i(x, "tier"), status: if i(x, "announce_state") == 3 { "Updating" } else if yes(&x["is_backup"]) { "Spare" } else if !tried { "Not contacted yet" } else if ok { "Working" } else if yes(&x["last_announce_timed_out"]) { "Timed out" } else { "Not working" }.into(), ok: tried && ok, message: if ok { String::new() } else { s(x, "last_announce_result").into() }, seeds: i(x, "seeder_count"), leeches: i(x, "leecher_count"), peers: i(x, "last_announce_peer_count"), next: if next > now { next - now } else { 0 }, number: i(x, "id"), fixed: false } }).collect())
    }
    pub fn peers(&self, id: &str) -> Res<Vec<Peer>> {
        let v = self.one(id, json!(["peers"]))?;
        Ok(v["peers"].as_array().into_iter().flatten().map(|x| { let a = s(x, "address"); Peer { address: if a.contains(':') { format!("[{a}]:{}", i(x, "port")) } else { format!("{a}:{}", i(x, "port")) }, client: s(x, "client_name").into(), flags: s(x, "flag_str").into(), country: String::new(), progress: f(x, "progress") as f32, dl: u(x, "rate_to_client"), ul: u(x, "rate_to_peer"), downloaded: u(x, "bytes_to_client"), uploaded: u(x, "bytes_to_peer") } }).collect())
    }
    pub fn seeds(&self, id: &str) -> Res<Vec<String>> { Ok(self.one(id, json!(["webseeds"]))?["webseeds"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(|x| x.to_string()).collect()) }
    pub fn pieces(&self, id: &str) -> Res<Vec<u8>> { let v = self.one(id, json!(["pieces", "piece_count"]))?; let b = crate::http::unbase64(s(&v, "pieces")); Ok((0..u(&v, "piece_count") as usize).map(|n| if b.get(n / 8).is_some_and(|x| x >> (7 - n % 8) & 1 == 1) { 2 } else { 0 }).collect()) }
    pub fn magnet(&self, id: &str) -> Res<String> { Ok(s(&self.one(id, json!(["magnet_link"]))?, "magnet_link").into()) }
}
pub fn ratio(r: f32) -> String { if r <= -2. { "∞".into() } else if r < 0. { "None yet".into() } else { format!("{r:.2}") } }

fn fill<'a>(t: &mut Torrent, at: &dyn Fn(&str) -> &'a Value, k: &mut dyn FnMut(&str) -> Text, full: bool) -> bool {
    let n = |x: &str| num(at(x)); let big = |x: &str| n(x).max(0) as u64; let fl = |x: &str| at(x).as_f64().unwrap_or(0.) as f32; let st = |x: &str| at(x).as_str().unwrap_or(""); let mut c = false;
    if &*t.name != st("name") { t.name = st("name").into(); c = true }
    let (dl, ul, left, size, code, err) = (big("rate_download"), big("rate_upload"), big("left_until_done"), big("size_when_done"), n("status"), n("error"));
    let state = if err == 3 { State::Error } else { match code { 0 => if left == 0 && size > 0 { State::Done } else { State::Stopped }, 1 | 2 => State::Checking, 3 | 5 => State::Queued, 4 => if fl("metadata_percent_complete") < 1. { State::Metadata } else if dl == 0 { State::Stalled } else { State::Downloading }, _ => if ul > 0 { State::Seeding } else { State::Idle } } };
    let e = k(if err == 0 { "" } else { st("error_string") });
    c |= set(&mut t.state, state) | set(&mut t.error, e) | set(&mut t.dl, dl) | set(&mut t.ul, ul) | set(&mut t.left, left) | set(&mut t.size, size) | set(&mut t.number, n("id")) | set(&mut t.progress, if code == 2 { fl("recheck_progress") } else { fl("percent_done") });
    c |= set(&mut t.downloaded, big("downloaded_ever")) | set(&mut t.uploaded, big("uploaded_ever")) | set(&mut t.ratio, fl("upload_ratio")) | set(&mut t.eta, n("eta").max(-1)) | set(&mut t.finished, n("done_date").max(0)) | set(&mut t.activity, n("activity_date").max(0));
    c |= set(&mut t.seeds, n("peers_sending_to_us") as i32) | set(&mut t.peers, n("peers_getting_from_us") as i32) | set(&mut t.queue, n("queue_position") as i32 + 1);
    if full {
        let host = k(at("trackers").as_array().and_then(|a| a.first()).and_then(|x| x["announce"].as_str()).map(host).unwrap_or("")); let dir = k(st("download_dir").trim_end_matches('/'));
        let l = k(&at("labels").as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")); let lim = |on: &str, v: &str| if yes(at(on)) { n(v) * 1000 } else { 0 };
        c |= set(&mut t.tracker, host) | set(&mut t.path, dir) | set(&mut t.tags, l) | set(&mut t.private, yes(at("is_private"))) | set(&mut t.added, n("added_date")) | set(&mut t.dl_limit, lim("download_limited", "download_limit")) | set(&mut t.ul_limit, lim("upload_limited", "upload_limit")) | set(&mut t.priority, n("bandwidth_priority") as i8);
    }
    c
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn names_go_both_ways() {
        for (m, a, b) in [("torrent_get", "hash_string", "hashString"), ("torrent_get", "file_count", "file-count"), ("torrent_set", "files_wanted", "files-wanted"), ("torrent_set", "seed_ratio_limit", "seedRatioLimit"), ("torrent_add", "download_dir", "download-dir"), ("torrent_add", "bandwidth_priority", "bandwidthPriority"), ("session_set", "seed_ratio_limited", "seedRatioLimited"), ("session_set", "alt_speed_down", "alt-speed-down"), ("session_get", "cache_size_mib", "cache-size-mb"), ("torrent_remove", "delete_local_data", "delete-local-data"), ("group_set", "honors_session_limits", "honorsSessionLimits")] { assert_eq!(old(m, a), b); assert_eq!(modern_name(b), a) }
        assert_eq!(modern_name("isUTP"), "is_utp"); assert_eq!(modern_name("already_fine"), "already_fine"); assert_eq!(modern_name("cumulative-stats"), "cumulative_stats");
    }
}
