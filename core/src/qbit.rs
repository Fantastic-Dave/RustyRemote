//! qBittorrent's WebUI API, versions 4.1 to 5.3.
use crate::{config::Profile, fmt, http::{Answer, Error, Http, Res, encode, refused}, model::*};
use serde_json::{Value, value::RawValue};
use std::{collections::{BTreeMap, HashSet}, sync::{Mutex, atomic::{AtomicI64, AtomicU32, Ordering::Relaxed}}};

pub struct Qbit { http: Http, user: String, pass: String, key: String, cookie: Mutex<String>, api: AtomicU32, version: Mutex<String>, rid: AtomicI64 }
type P<'a> = &'a [(&'a str, &'a str)];
type F<'a> = &'a [(&'a str, &'a str, &'a [u8])];

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
fn i(v: &Value, k: &str) -> i64 { v[k].as_i64().or_else(|| v[k].as_f64().map(|f| f as i64)).unwrap_or(0) }
fn u(v: &Value, k: &str) -> u64 { i(v, k).max(0) as u64 }
fn f(v: &Value, k: &str) -> f64 { v[k].as_f64().unwrap_or(0.) }
fn b(v: &Value, k: &str) -> bool { v[k].as_bool().unwrap_or(false) }
fn yes(x: bool) -> &'static str { if x { "true" } else { "false" } }
pub fn host(url: &str) -> &str { let r = url.split_once("://").map_or(url, |x| x.1); r.split(['/', ':', '?']).next().unwrap_or(r) }
fn state(s: &str) -> State {
    match s {
        "downloading" | "forcedDL" => State::Downloading, "stalledDL" => State::Stalled, "metaDL" | "forcedMetaDL" => State::Metadata,
        "uploading" | "forcedUP" => State::Seeding, "stalledUP" => State::Idle, "stoppedDL" | "pausedDL" => State::Stopped, "stoppedUP" | "pausedUP" => State::Done,
        "queuedDL" | "queuedUP" => State::Queued, "checkingDL" | "checkingUP" | "checkingResumeData" | "allocating" => State::Checking, "moving" => State::Moving, "error" | "missingFiles" => State::Error, _ => State::Stopped,
    }
}

impl Qbit {
    pub fn new(p: &Profile) -> Self { Qbit { http: Http::new(p), user: p.user.clone(), pass: p.pass.clone(), key: p.api_key.trim().into(), cookie: Default::default(), api: AtomicU32::new(0), version: Default::default(), rid: AtomicI64::new(0) } }
    /// API version as one number: 2.11.4 is 21104.
    pub fn api(&self) -> u32 { self.api.load(Relaxed) }
    pub fn version(&self) -> String { self.version.lock().unwrap().clone() }

    pub fn login(&self) -> Res<()> {
        if self.key.is_empty() && !(self.user.is_empty() && self.pass.is_empty()) {
            let body = format!("username={}&password={}", encode(&self.user), encode(&self.pass)); let origin = self.http.base.clone();
            let a = self.http.send("POST", "/api/v2/auth/login", &[("Referer", &origin)], "application/x-www-form-urlencoded", Some(body.as_bytes()))?;
            match a.status { 200..=299 if a.text().trim() != "Fails." => (), 403 => return Err(Error::Denied("qBittorrent has banned this device for too many wrong passwords. Wait a while, or restart qBittorrent.".into())), 200 | 401 => return Err(Error::Denied("Wrong user name or password.".into())), 404 => return Err(Error::Offline("There's no qBittorrent web interface at that address.".into())), c => return Err(Error::Offline(format!("Signing in failed (error {c})."))) }
            if !a.cookie.is_empty() { *self.cookie.lock().unwrap() = a.cookie }
        }
        let v = self.once("GET", "app/webapiVersion", &[], &[])?;
        match v.status { 200 => (), 401 | 403 => return Err(Error::Denied(if self.key.is_empty() { "qBittorrent wants a user name and password." } else { "qBittorrent didn't accept the API key." }.into())), _ => return Err(Error::Offline("There's no qBittorrent web interface at that address.".into())) }
        let t = v.text(); let n: Vec<u32> = t.trim().split('.').filter_map(|x| x.parse().ok()).collect();
        if n.len() < 2 || t.len() > 20 { return Err(Error::Offline("Whatever answers at that address isn't qBittorrent.".into())) }
        self.api.store(n[0] * 10000 + n[1] * 100 + n.get(2).unwrap_or(&0), Relaxed);
        *self.version.lock().unwrap() = self.once("GET", "app/version", &[], &[])?.text().trim().trim_start_matches('v').into();
        self.rid.store(0, Relaxed); Ok(())
    }
    fn once(&self, method: &str, path: &str, p: P, files: F) -> Res<Answer> {
        let cookie = self.cookie.lock().unwrap().clone(); let bearer = format!("Bearer {}", self.key); let mut h: Vec<(&str, &str)> = vec![];
        if !cookie.is_empty() { h.push(("Cookie", &cookie)) } if !self.key.is_empty() { h.push(("Authorization", &bearer)) }
        let form = || p.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&"); let at = format!("/api/v2/{path}");
        if method == "GET" { let q = form(); return self.http.send("GET", &if q.is_empty() { at } else { format!("{at}?{q}") }, &h, "", None) }
        if files.is_empty() { return self.http.send("POST", &at, &h, "application/x-www-form-urlencoded", Some(form().as_bytes())) }
        const EDGE: &str = "----RustyRemote7d1f0c2b9a"; let mut m: Vec<u8> = vec![];
        for (k, v) in p { m.extend_from_slice(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes()) }
        for (k, name, d) in files { m.extend_from_slice(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"{k}\"; filename=\"{}\"\r\nContent-Type: application/x-bittorrent\r\n\r\n", name.replace(['"', '\r', '\n'], "_")).as_bytes()); m.extend_from_slice(d); m.extend_from_slice(b"\r\n") }
        m.extend_from_slice(format!("--{EDGE}--\r\n").as_bytes());
        self.http.send("POST", &at, &h, &format!("multipart/form-data; boundary={EDGE}"), Some(&m))
    }
    /// One call. Signs in (again) when that's needed.
    pub fn ask(&self, method: &str, path: &str, p: P, files: F) -> Res<Answer> {
        if self.api() == 0 { self.login()? }
        let mut a = self.once(method, path, p, files)?;
        if matches!(a.status, 401 | 403) { self.login()?; a = self.once(method, path, p, files)? }
        if (200..300).contains(&a.status) { return Ok(a) }
        let t = a.text(); let t = t.trim(); let t = if t.starts_with('<') || t.len() > 300 || t == "Not Found" || t == "Endpoint does not exist" { "" } else { t };
        refused(match (a.status, t) { (404, "") => "qBittorrent doesn't know that, or no longer has it. This version of it may lack the feature.".into(), (409, "") => "qBittorrent couldn't do that in the current state.".to_string(), (c, "") => format!("qBittorrent answered with error {c}."), (_, t) => t.to_string() })
    }
    pub fn get(&self, path: &str, p: P) -> Res<Value> { let a = self.ask("GET", path, p, &[])?; serde_json::from_slice(&a.body).map_err(|_| Error::Refused("qBittorrent's answer couldn't be read.".into())) }
    pub fn post(&self, path: &str, p: P) -> Res<()> { self.ask("POST", path, p, &[]).map(|_| ()) }

    pub fn poll(&self, st: &Mutex<Store>) -> Res<()> {
        let rid = self.rid.load(Relaxed).to_string(); let body = self.ask("GET", "sync/maindata", &[("rid", &rid)], &[])?.body; let bad = |_| Error::Refused("qBittorrent's answer couldn't be read.".into());
        // Torrents are read one at a time from the answer as it came. Thousands of them at once would take many times the memory.
        let mut parts: BTreeMap<&str, &RawValue> = serde_json::from_slice(&body).map_err(bad)?; let torrents: Option<BTreeMap<std::borrow::Cow<str>, &RawValue>> = parts.remove("torrents").and_then(|t| serde_json::from_str(t.get()).ok()); parts.remove("trackers");
        let v = Value::Object(parts.into_iter().filter_map(|(k, x)| Some((k.to_string(), serde_json::from_str(x.get()).ok()?))).collect());
        let mut st = st.lock().unwrap(); let full = b(&v, "full_update"); self.rid.store(i(&v, "rid"), Relaxed);
        if let Some(t) = torrents {
            for (id, x) in &t { if let Ok(x) = serde_json::from_str::<Value>(x.get()) { st.put(id, |t, k| fill(t, &x, k)) } }
            if full { let ids: HashSet<Text> = t.keys().map(|k| (&**k).into()).collect(); st.keep_only(&ids) }
        } else if full { st.keep_only(&HashSet::new()) }
        for g in v["torrents_removed"].as_array().into_iter().flatten().filter_map(|x| x.as_str()) { st.remove(g) }
        let mut more = false;
        if full { more |= set(&mut st.categories, Default::default()); more |= set(&mut st.tags, vec![]) }
        if let Some(c) = v["categories"].as_object() { for (n, x) in c { let old = st.categories.get(n).cloned().unwrap_or_default(); st.categories.insert(n.clone(), x["savePath"].as_str().map_or(old, |s| s.to_string())); } more = true }
        for g in v["categories_removed"].as_array().into_iter().flatten().filter_map(|x| x.as_str()) { st.categories.remove(g); more = true }
        for g in v["tags"].as_array().into_iter().flatten().filter_map(|x| x.as_str()) { if !st.tags.iter().any(|t| t == g) { st.tags.push(g.into()); st.tags.sort(); more = true } }
        for g in v["tags_removed"].as_array().into_iter().flatten().filter_map(|x| x.as_str()) { st.tags.retain(|t| t != g); more = true }
        if more { st.rev = st.rev.wrapping_add(1) }
        let x = &v["server_state"]; let mut t = st.totals.clone(); if t.version.is_empty() { t.version = self.version() }
        macro_rules! take { ($($at:ident $key:literal $how:ident),*) => { $(if !x[$key].is_null() { t.$at = $how(x, $key) as _; })* } }
        take!(dl "dl_info_speed" u, ul "up_info_speed" u, dl_limit "dl_rate_limit" i, ul_limit "up_rate_limit" i, slow "use_alt_speed_limits" b, free "free_space_on_disk" i, session_dl "dl_info_data" u, session_ul "up_info_data" u, ever_dl "alltime_dl" u, ever_ul "alltime_ul" u, dht "dht_nodes" i, queueing "queueing" b);
        if let Some(c) = x["connection_status"].as_str() { t.connection = c.into() }
        st.set_totals(t); Ok(())
    }
    /// Forget what was seen before, so the next poll fetches everything.
    pub fn afresh(&self) { self.rid.store(0, Relaxed) }

    fn many(&self, path: &str, ids: &[Text], more: P) -> Res<()> { if ids.is_empty() { return Ok(()) } let h = ids.join("|"); let mut p = vec![("hashes", h.as_str())]; p.extend_from_slice(more); self.post(path, &p) }
    pub fn act(&self, ids: &[Text], a: &Act, st: &Mutex<Store>) -> Res<()> {
        let m = |p: &str, x: P| self.many(p, ids, x); let first = ids.first().map(|x| &**x).unwrap_or("");
        let differ = |f: &dyn Fn(&Torrent) -> bool| -> Vec<Text> { let st = st.lock().unwrap(); ids.iter().filter(|i| st.get(i).is_some_and(f)).cloned().collect() };
        if self.api() == 0 { self.login()? } let new = self.api() >= 21100;
        match a {
            Act::Start => m(if new { "torrents/start" } else { "torrents/resume" }, &[]), Act::Stop => m(if new { "torrents/stop" } else { "torrents/pause" }, &[]),
            Act::ForceStart(on) => m("torrents/setForceStart", &[("value", yes(*on))]), Act::Recheck => m("torrents/recheck", &[]), Act::Announce => m("torrents/reannounce", &[]),
            Act::Delete { files } => m("torrents/delete", &[("deleteFiles", yes(*files))]),
            Act::QueueTop => m("torrents/topPrio", &[]), Act::QueueUp => m("torrents/increasePrio", &[]), Act::QueueDown => m("torrents/decreasePrio", &[]), Act::QueueBottom => m("torrents/bottomPrio", &[]),
            Act::Location { path, .. } => m("torrents/setLocation", &[("location", path)]),
            Act::Rename(n) => self.post("torrents/rename", &[("hash", first), ("name", n)]), Act::Comment(c) => m("torrents/setComment", &[("comment", c)]),
            Act::Category(c) => { if !c.is_empty() && !st.lock().unwrap().categories.contains_key(c) { let _ = self.post("torrents/createCategory", &[("category", c), ("savePath", "")]); } m("torrents/setCategory", &[("category", c)]) }
            Act::Tags(t) => { let t = t.join(","); if self.api() >= 21104 { m("torrents/setTags", &[("tags", &t)]) } else { m("torrents/removeTags", &[("tags", "")])?; if t.is_empty() { Ok(()) } else { m("torrents/addTags", &[("tags", &t)]) } } }
            Act::DownLimit(n) => m("torrents/setDownloadLimit", &[("limit", &n.to_string())]), Act::UpLimit(n) => m("torrents/setUploadLimit", &[("limit", &n.to_string())]),
            Act::Share { ratio, time, idle, after } => { let t = |x: &Option<i64>| x.map_or("-2".into(), |v| if v < 0 { "-1".into() } else { v.to_string() }); let r = ratio.map_or("-2".into(), |v| if v < 0. { "-1".to_string() } else { v.to_string() }); m("torrents/setShareLimits", &[("ratioLimit", &r), ("seedingTimeLimit", &t(time)), ("inactiveSeedingTimeLimit", &t(idle)), ("shareLimitsMode", "Default"), ("shareLimitAction", if after.is_empty() { "Default" } else { after })]) }
            Act::Sequential(on) => self.many("torrents/toggleSequentialDownload", &differ(&|t| t.sequential != *on), &[]), Act::FirstLast(on) => self.many("torrents/toggleFirstLastPiecePrio", &differ(&|t| t.first_last != *on), &[]),
            Act::SuperSeed(on) => m("torrents/setSuperSeeding", &[("value", yes(*on))]), Act::Auto(on) => m("torrents/setAutoManagement", &[("enable", yes(*on))]),
            Act::AddPeers(p) => m("torrents/addPeers", &[("peers", &words(p))]),
            Act::AddTrackers(t) => { for id in ids { self.post("torrents/addTrackers", &[("hash", id), ("urls", t)])? } Ok(()) }
            Act::RemoveTracker(t) => self.post("torrents/removeTrackers", &[("hash", first), ("urls", &self.listed(t))]),
            Act::EditTracker { from, to } => self.post("torrents/editTracker", &[("hash", first), ("url", from), ("origUrl", from), ("newUrl", to)]),
            Act::AddSeed(x) => self.post("torrents/addWebSeeds", &[("hash", first), ("urls", &words(x))]), Act::RemoveSeed(x) => self.post("torrents/removeWebSeeds", &[("hash", first), ("urls", &encode(x))]),
            Act::FilePriority { files, to } => { let l = files.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("|"); let w = match to { Want::Skip => "0", Want::Low | Want::Normal => "1", Want::High => "6", Want::Max => "7" }; self.post("torrents/filePrio", &[("hash", first), ("id", &l), ("priority", w)]) }
            Act::RenamePath { from, to, folder } => self.post(if *folder { "torrents/renameFolder" } else { "torrents/renameFile" }, &[("hash", first), ("oldPath", from), ("newPath", to)]),
            Act::Priority(_) | Act::Group(_) | Act::PeerLimit(_) | Act::HonourLimits(_) => refused("qBittorrent has no such setting."),
        }
    }
    /// Newer versions undo %-codes in this list, so there it's written twice over.
    fn listed(&self, t: &str) -> String { if self.api() >= 21103 { t.replace('%', "%25") } else { t.into() } }

    pub fn add(&self, a: &Add) -> Res<usize> {
        if self.api() == 0 { self.login()? }
        // Files can only be left out once the torrent is there, so it's held back until that's done.
        let pick = !a.unwanted.is_empty() && a.files.len() == 1; let hold = a.stopped || pick; let (dl, ul) = (a.dl_limit.to_string(), a.ul_limit.to_string()); let tags = a.tags.join(",");
        let mut p: Vec<(&str, &str)> = vec![("stopped", yes(hold)), ("paused", yes(hold))];
        for (k, v) in [("urls", a.links.trim()), ("savepath", &a.path), ("category", &a.category), ("tags", &tags), ("rename", &a.rename), ("contentLayout", &a.layout), ("stopCondition", &a.stop_when), ("cookie", &a.cookies)] { if !v.is_empty() { p.push((k, v)) } }
        for (k, v) in [("addToTopOfQueue", a.top), ("sequentialDownload", a.sequential), ("firstLastPiecePrio", a.first_last)] { if v { p.push((k, "true")) } }
        if a.skip_check { p.push(("skip_checking", "true")); p.push(("seedMode", "true")) } if let Some(x) = a.auto { p.push(("autoTMM", yes(x))) } else if !a.path.is_empty() { p.push(("autoTMM", "false")) }
        if a.dl_limit > 0 { p.push(("dlLimit", &dl)) } if a.ul_limit > 0 { p.push(("upLimit", &ul)) }
        let files: Vec<(&str, &str, &[u8])> = a.files.iter().map(|(n, d)| ("torrents", n.as_str(), d.as_slice())).collect();
        // Without a file it still has to be a multi-part form for the oldest versions.
        let empty: [(&str, &str, &[u8]); 0] = []; let r = self.ask("POST", "torrents/add", &p, if files.is_empty() { &empty } else { &files })?; let t = r.text();
        if t.trim() == "Fails." { return refused("qBittorrent didn't take it. It may already be in the list, or the link may be broken.") }
        let v: Value = serde_json::from_str(&t).unwrap_or_default(); if i(&v, "failure_count") > 0 && i(&v, "success_count") + i(&v, "pending_count") == 0 { return refused("qBittorrent didn't take it. It may already be in the list.") }
        if pick && let Some(m) = crate::metainfo::parse(&a.files[0].1) {
            let id: Text = m.hash.as_str().into(); let l = a.unwanted.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("|");
            let mut done = self.post("torrents/filePrio", &[("hash", &id), ("id", &l), ("priority", "0")]);
            for _ in 0..20 { if done.is_ok() { break } std::thread::sleep(std::time::Duration::from_millis(250)); done = self.post("torrents/filePrio", &[("hash", &id), ("id", &l), ("priority", "0")]) }
            done?; if !a.stopped { self.act(&[id], &Act::Start, &Mutex::new(Store::default()))? }
        }
        Ok(a.files.len() + a.links.lines().filter(|l| !l.trim().is_empty()).count())
    }

    pub fn info(&self, id: &str) -> Res<Vec<(String, String)>> {
        let v = self.get("torrents/properties", &[("hash", id)])?; let d = |k: &str| fmt::date(i(&v, k)); let by = |k: &str| fmt::bytes(u(&v, k)); let sp = |k: &str| fmt::speed(u(&v, k));
        let mut o = vec![
            ("Saved in", s(&v, "save_path").to_string()), ("Unfinished files in", s(&v, "download_path").into()), ("Size", format!("{} ({} pieces of {})", by("total_size"), i(&v, "pieces_num"), by("piece_size"))), ("Pieces here", format!("{} of {}", i(&v, "pieces_have"), i(&v, "pieces_num"))),
            ("Downloaded", format!("{} ({} this session)", by("total_downloaded"), by("total_downloaded_session"))), ("Uploaded", format!("{} ({} this session)", by("total_uploaded"), by("total_uploaded_session"))), ("Wasted", by("total_wasted")), ("Ratio", format!("{:.2}", f(&v, "share_ratio"))),
            ("Average speed", format!("↓ {}  ↑ {}", sp("dl_speed_avg"), sp("up_speed_avg"))), ("Limits", format!("↓ {}  ↑ {}", fmt::limit(i(&v, "dl_limit")), fmt::limit(i(&v, "up_limit")))),
            ("Seeds", format!("{} connected, {} in all", i(&v, "seeds"), i(&v, "seeds_total"))), ("Peers", format!("{} connected, {} in all", i(&v, "peers"), i(&v, "peers_total"))), ("Connections", format!("{} of {}", i(&v, "nb_connections"), i(&v, "nb_connections_limit"))),
            ("Active for", fmt::span(i(&v, "time_elapsed"))), ("Seeded for", fmt::span(i(&v, "seeding_time"))), ("Next announce", fmt::span(i(&v, "reannounce"))),
            ("Added", d("addition_date")), ("Finished", d("completion_date")), ("Last seen complete", d("last_seen")), ("Made on", d("creation_date")), ("Made by", s(&v, "created_by").into()), ("Comment", s(&v, "comment").into()),
            ("Hash", s(&v, "infohash_v1").into()), ("Hash v2", s(&v, "infohash_v2").into()),
        ];
        if s(&v, "infohash_v1").is_empty() && s(&v, "infohash_v2").is_empty() { o.push(("Hash", id.into())) }
        Ok(o.into_iter().filter(|x| !x.1.trim().is_empty()).map(|(a, b)| (a.into(), b)).collect())
    }
    pub fn files(&self, id: &str) -> Res<Vec<File>> {
        let v = self.get("torrents/files", &[("hash", id)])?;
        Ok(v.as_array().into_iter().flatten().enumerate().map(|(n, x)| File { index: x["index"].as_u64().unwrap_or(n as u64) as usize, name: s(x, "name").into(), size: u(x, "size"), progress: f(x, "progress") as f32, want: match i(x, "priority") { 0 => Want::Skip, 6 => Want::High, 7 => Want::Max, _ => Want::Normal } }).collect())
    }
    pub fn trackers(&self, id: &str) -> Res<Vec<Tracker>> {
        let v = self.get("torrents/trackers", &[("hash", id)])?; let now = fmt::now();
        Ok(v.as_array().into_iter().flatten().map(|x| { let st = i(x, "status"); let fixed = s(x, "url").starts_with("** ["); let next = i(x, "next_announce"); Tracker { url: s(x, "url").trim_matches(['*', ' ', '[', ']']).into(), tier: i(x, "tier").max(-1), status: ["Turned off", "Not contacted yet", "Working", "Updating", "Not working", "Tracker error", "Unreachable"].get(st as usize).unwrap_or(&"").to_string(), ok: st == 2, message: s(x, "msg").into(), seeds: i(x, "num_seeds"), leeches: i(x, "num_leeches"), peers: i(x, "num_peers"), next: if next > now { next - now } else { 0 }, number: 0, fixed } }).collect())
    }
    pub fn peers(&self, id: &str) -> Res<Vec<Peer>> {
        let v = self.get("sync/torrentPeers", &[("hash", id), ("rid", "0")])?;
        Ok(v["peers"].as_object().into_iter().flatten().map(|(k, x)| Peer { address: k.clone(), client: s(x, "client").into(), flags: s(x, "flags").into(), country: s(x, "country").into(), progress: f(x, "progress") as f32, dl: u(x, "dl_speed"), ul: u(x, "up_speed"), downloaded: u(x, "downloaded"), uploaded: u(x, "uploaded") }).collect())
    }
    pub fn seeds(&self, id: &str) -> Res<Vec<String>> { Ok(self.get("torrents/webseeds", &[("hash", id)])?.as_array().into_iter().flatten().map(|x| s(x, "url").to_string()).collect()) }
    /// 0 missing, 1 being fetched, 2 here.
    pub fn pieces(&self, id: &str) -> Res<Vec<u8>> { Ok(self.get("torrents/pieceStates", &[("hash", id)])?.as_array().into_iter().flatten().map(|x| x.as_u64().unwrap_or(0) as u8).collect()) }
    pub fn magnet(&self, id: &str) -> Res<String> { let v = self.get("torrents/info", &[("hashes", id)])?; Ok(s(&v[0], "magnet_uri").into()) }
}
/// Any mix of spaces, commas and new lines becomes the bars qBittorrent wants.
fn words(t: &str) -> String { t.split(|c: char| c.is_whitespace() || c == ',' || c == '|').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("|") }

/// Copies what changed, and says whether anything did.
fn fill(t: &mut Torrent, x: &Value, k: &mut dyn FnMut(&str) -> Text) -> bool {
    let mut c = false; let Some(o) = x.as_object() else { return false };
    for (key, v) in o {
        let n = || v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).unwrap_or(0); let big = || n().max(0) as u64; let on = || v.as_bool().unwrap_or(false); let st = || v.as_str().unwrap_or("");
        c |= match key.as_str() {
            "name" => &*t.name != st() && { t.name = st().into(); true },
            "state" => { let e = if st() == "missingFiles" { "Files are missing" } else if st() == "error" { "Stopped by an error" } else { "" }; let e = k(e); set(&mut t.error, e) | set(&mut t.state, state(st())) }
            "progress" => set(&mut t.progress, v.as_f64().unwrap_or(0.) as f32), "ratio" => set(&mut t.ratio, v.as_f64().unwrap_or(0.) as f32), "size" => set(&mut t.size, big()), "amount_left" => set(&mut t.left, big()),
            "downloaded" => set(&mut t.downloaded, big()), "uploaded" => set(&mut t.uploaded, big()), "dlspeed" => set(&mut t.dl, big()), "upspeed" => set(&mut t.ul, big()),
            "eta" => set(&mut t.eta, if n() >= 8640000 { -1 } else { n() }), "added_on" => set(&mut t.added, n()), "completion_on" => set(&mut t.finished, n().max(0)), "last_activity" => set(&mut t.activity, n().max(0)),
            "num_seeds" => set(&mut t.seeds, n() as i32), "num_complete" => set(&mut t.seeds_all, n() as i32), "num_leechs" => set(&mut t.peers, n() as i32), "num_incomplete" => set(&mut t.peers_all, n() as i32), "priority" => set(&mut t.queue, n().max(0) as i32),
            "dl_limit" => set(&mut t.dl_limit, n().max(0)), "up_limit" => set(&mut t.ul_limit, n().max(0)),
            "category" => { let x = k(st()); set(&mut t.category, x) } "tags" => { let x = k(st()); set(&mut t.tags, x) } "tracker" => { let x = k(host(st())); set(&mut t.tracker, x) } "save_path" => { let x = k(st()); set(&mut t.path, x) }
            "seq_dl" => set(&mut t.sequential, on()), "f_l_piece_prio" => set(&mut t.first_last, on()), "super_seeding" => set(&mut t.super_seed, on()), "force_start" => set(&mut t.forced, on()), "auto_tmm" => set(&mut t.auto, on()), "private" => set(&mut t.private, on()),
            _ => false,
        };
    }
    c
}
