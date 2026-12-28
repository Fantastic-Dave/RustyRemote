//! Drives everything against a real server and changes its data, so never point it at one you care about:
//!     cargo run -p rustyremote-core --example live -- qbittorrent 127.0.0.1:8080 admin adminadmin
use rustyremote_core::{catalogue::{self, Ask}, config::Profile, http::Error, prefs, *};
use serde_json::{Map, Value, json};
use std::{sync::Mutex, time::Duration};

fn torrent(name: &str) -> Vec<u8> {
    let mut d = b"d8:announce33:http://127.0.0.1:1/first/announce4:infod5:filesl".to_vec();
    for (n, l) in [("a.bin", 40000), ("b.bin", 50000), ("c.bin", 60000)] { d.extend(format!("d6:lengthi{l}e4:pathl3:sub{}:{n}ee", n.len()).bytes()) }
    d.extend(format!("e4:name{}:{name}12:piece lengthi16384e6:pieces200:", name.len()).bytes()); d.extend([7u8; 200]); d.extend(b"ee"); d
}
struct Run { bad: Mutex<Vec<String>> }
impl Run {
    fn ok<T>(&self, what: &str, r: Result<T, Error>) -> Option<T> { match r { Ok(v) => { println!("  ok    {what}"); Some(v) } Err(e) => { println!("  FAIL  {what}: {e}"); self.bad.lock().unwrap().push(what.into()); None } } }
    fn is(&self, what: &str, yes: bool) { println!("  {}  {what}", if yes { "ok  " } else { "FAIL" }); if !yes { self.bad.lock().unwrap().push(what.into()) } }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect(); let q = a[0].starts_with('q');
    let mut p = Profile { kind: if q { Kind::Qbittorrent } else { Kind::Transmission }, host: a[1].clone(), user: a.get(2).cloned().unwrap_or_default(), pass: a.get(3).cloned().unwrap_or_default(), ..Default::default() }; p.tidy();
    let r = Run { bad: Mutex::new(vec![]) }; let c = Client::new(&p);
    if !p.pass.is_empty() { let mut w = p.clone(); w.pass = "wrong".into(); r.is("a wrong password is noticed", matches!(Client::new(&w).login(), Err(Error::Denied(_)))) }
    let mut w = p.clone(); w.port = 1; r.is("nobody home is noticed", matches!(Client::new(&w).login(), Err(Error::Offline(_))));
    if r.ok("sign in", c.login()).is_none() { std::process::exit(1) }
    let level = match &c.api { client::Api::Q(x) => x.api(), client::Api::T(x) => x.rpc() }; println!("  {} {} (API {level})", p.kind.name(), c.version());
    r.ok("first look", c.poll());
    let file = torrent("live test"); let m = metainfo::parse(&file).unwrap(); let id: Text = m.hash.as_str().into(); let one = [id.clone()]; let _ = c.act(&one, &Act::Delete { files: true }); std::thread::sleep(Duration::from_millis(500));
    let add = Add { files: vec![("live.torrent".into(), file.clone())], stopped: true, tags: vec!["red".into(), "blue".into()], category: if q { "films".into() } else { String::new() }, unwanted: vec![1], dl_limit: 1_000_000, ..Default::default() };
    if q { let _ = c.q().unwrap().post("torrents/createCategory", &[("category", "films"), ("savePath", "")]); }
    r.ok("add a file", c.add(&add)); let see = || { for _ in 0..3 { std::thread::sleep(Duration::from_millis(700)); let _ = c.poll(); } c.store.lock().unwrap().get(&id).cloned() };
    let Some(t) = see() else { println!("  FAIL  it never showed up"); std::process::exit(1) }; println!("  {t:?}");
    r.is("name", &*t.name == "live test"); r.is("size leaves out the skipped file", t.size < 150000 && t.size >= 100000); r.is("stopped", t.stopped()); if q || level >= 16 { r.is("tags", t.has_tag("red") && t.has_tag("blue")) } if q { r.is("category", &*t.category == "films") } if !q || level >= 21104 { r.is("tracker", &*t.tracker == "127.0.0.1") } r.is("download limit", (900_000..=1_100_000).contains(&t.dl_limit));
    r.is("adding it twice is refused", c.add(&add).is_err() || q && level >= 21100);
    let f = r.ok("files", c.files(&id)).unwrap_or_default(); r.is("three files, one skipped", f.len() == 3 && f[1].want == Want::Skip && f[0].want == Want::Normal && f[2].size == 60000);
    r.ok("file priority", c.act(&one, &Act::FilePriority { files: vec![0], to: Want::High })); r.is("file priority holds", c.files(&id).is_ok_and(|f| f[0].want == Want::High));
    r.ok("tracker added", c.act(&one, &Act::AddTrackers("http://127.0.0.1:2/second%20x/announce".into()))); let tr = r.ok("trackers", c.trackers(&id)).unwrap_or_default(); let second = tr.iter().find(|t| t.url.contains(":2/")).map(|t| t.url.clone()).unwrap_or_default(); r.is("tracker shows", !second.is_empty());
    r.ok("tracker changed", c.act(&one, &Act::EditTracker { from: second, to: "http://127.0.0.1:3/third/announce".into() })); let tr = c.trackers(&id).unwrap_or_default(); r.is("change shows", tr.iter().any(|t| t.url.contains(":3/")) && !tr.iter().any(|t| t.url.contains(":2/")));
    r.ok("tracker removed", c.act(&one, &Act::RemoveTracker("http://127.0.0.1:3/third/announce".into()))); r.is("removal shows", c.trackers(&id).is_ok_and(|t| !t.iter().any(|t| t.url.contains(":3/")) && t.iter().any(|t| t.url.contains(":1/"))));
    r.ok("rename a file", c.act(&one, &Act::RenamePath { from: "live test/sub/a.bin".into(), to: "live test/sub/z.bin".into(), folder: false })); std::thread::sleep(Duration::from_millis(500)); r.is("rename shows", c.files(&id).is_ok_and(|f| f.iter().any(|f| f.name.ends_with("sub/z.bin"))));
    r.ok("rename a folder", c.act(&one, &Act::RenamePath { from: "live test/sub".into(), to: "live test/dir".into(), folder: true })); std::thread::sleep(Duration::from_millis(500)); r.is("folder rename shows", c.files(&id).is_ok_and(|f| f.iter().all(|f| f.name.contains("/dir/"))));
    r.ok("rename", c.act(&one, &Act::Rename("new name".into())));
    for (n, x) in [("no download limit", Act::DownLimit(0)), ("upload limit", Act::UpLimit(300_000)), ("own share limits", Act::Share { ratio: Some(1.5), time: Some(60), idle: Some(30), after: String::new() }), ("no share limits", Act::Share { ratio: Some(-1.), time: Some(-1), idle: Some(-1), after: String::new() }), ("the server's share limits", Act::Share { ratio: None, time: None, idle: None, after: String::new() }), ("tags replaced", Act::Tags(vec!["green".into()])), ("start", Act::Start), ("announce", Act::Announce), ("force start", Act::ForceStart(true)), ("check", Act::Recheck), ("stop", Act::Stop), ("move", Act::Location { path: "/tmp/elsewhere".into(), relocate: true })] { r.ok(n, c.act(&one, &x)); std::thread::sleep(Duration::from_millis(200)) }
    if q || level >= 16 { let _ = see(); r.ok("two tags more", c.act(&one, &Act::Tag("extra,blue".into(), true))); r.is("all three tags show", see().is_some_and(|t| ["green", "extra", "blue"].iter().all(|x| t.has_tag(x)))); r.ok("one tag less", c.act(&one, &Act::Tag("extra".into(), false))); r.ok("and another", c.act(&one, &Act::Tag("blue".into(), false))); }
    std::thread::sleep(Duration::from_secs(2)); r.is("moved", see().is_some_and(|t| t.path.ends_with("/elsewhere")));
    if q || level >= 18 { r.ok("in order", c.act(&one, &Act::Sequential(true))); }
    if q { r.ok("queueing on", c.q().unwrap().post("app/setPreferences", &[("json", "{\"queueing_enabled\":true}")])); for (n, x) in [("first and last first", Act::FirstLast(true)), ("super seeding", Act::SuperSeed(true)), ("automatic management", Act::Auto(true)), ("manual again", Act::Auto(false)), ("another category", Act::Category("new one".into())), ("add a web seed", Act::AddSeed("http://127.0.0.1:9/seed".into()))] { if matches!(x, Act::AddSeed(_)) && level < 21103 { continue } r.ok(n, c.act(&one, &x)); } } else { for (n, x) in [("priority", Act::Priority(1)), ("peer limit", Act::PeerLimit(20)), ("own limits only", Act::HonourLimits(false))] { r.ok(n, c.act(&one, &x)); } }
    for (n, x) in [("queue top", Act::QueueTop), ("queue up", Act::QueueUp), ("queue down", Act::QueueDown), ("queue bottom", Act::QueueBottom)] { r.ok(n, c.act(&one, &x)); }
    std::thread::sleep(Duration::from_secs(1)); let t = see().unwrap_or_default(); println!("  {t:?}"); r.is("new name shows", &*t.name == "new name"); if q || level >= 16 { r.is("only the new tag", &*t.tags == "green") } r.is("limits show", t.dl_limit == 0 && (250_000..350_000).contains(&t.ul_limit)); if q { r.is("in order shows", t.sequential && t.first_last); r.is("new category shows", &*t.category == "new one") }
    for (k, v) in r.ok("details", c.info(&id)).unwrap_or_default() { println!("        {k}: {v}") } r.ok("peers", c.peers(&id)); r.ok("web seeds", c.seeds(&id)); r.is("ten pieces", r.ok("pieces", c.pieces(&id)).is_some_and(|p| p.len() == 10)); r.is("magnet", r.ok("magnet link", c.magnet(&id)).is_some_and(|m| m.starts_with("magnet:?") && metainfo::magnet_hash(&m).as_deref() == Some(&*id)));
    r.ok("slow mode on", c.slow(true)); let _ = see(); r.is("slow mode shows", c.store.lock().unwrap().totals.slow); r.ok("slow mode off", c.slow(false)); let _ = see(); r.is("slow mode off shows", !c.store.lock().unwrap().totals.slow);
    r.ok("set limits", c.set_limits([2_048_000, 0, 1_024_000, 512_000])); r.is("limits hold", c.limits().is_ok_and(|l| (l[0] - 2_048_000).abs() < 2000 && l[1] == 0 && (l[2] - 1_024_000).abs() < 2000 && (l[3] - 512_000).abs() < 2000)); if !q || level >= 21500 { r.ok("free space", c.free("/tmp")); }
    let s = r.ok("settings", c.settings()).unwrap_or_default(); println!("  {} settings, {} fields", s.len(), prefs::fields(p.kind, &s).len());
    // Every setting is sent back just as it came, through the same reading and showing the screen does.
    let mut same = Map::new(); for f in prefs::fields(p.kind, &s) { if matches!(f.how, prefs::How::Fixed | prefs::How::Secret | prefs::How::Interface) || f.key.starts_with("web_ui") || ["use_https", "random_port", "current_interface_name", "locale", "version", "units"].contains(&f.key.as_str()) { continue } let v = &s[&f.key]; match f.read(&f.show(v), v) { Ok(n) => { if f.how != prefs::How::Rate && n != *v && n.as_f64() != v.as_f64() { r.is(&format!("{} reads back ({v} became {n})", f.key), false) } same.insert(f.key, n); } Err(e) => r.is(&e, false) } }
    r.ok("send every setting back", c.change(&same)); let mut one_thing = Map::new(); let k = if q { "max_connec" } else { "peer_limit_global" }; one_thing.insert(k.into(), json!(321)); r.ok("change one setting", c.change(&one_thing)); r.is("it holds", c.settings().is_ok_and(|s| s[k] == 321));
    println!("  -- every call in the catalogue"); let mut unknown = vec![];
    for call in catalogue::calls(p.kind) {
        if ["app/shutdown", "session_close", "auth/logout", "app/setPreferences", "session_set", "torrents/delete", "torrent_remove", "transfer/pauseSession", "app/rotateAPIKey"].contains(&call.name) { continue }
        let v: Vec<(String, String)> = call.params.iter().filter(|p| p.must || p.ask == Ask::Torrents).map(|p| (p.name.to_string(), match (p.name, p.ask) { (_, Ask::Torrents | Ask::One) => id.to_string(), ("fields", _) => "id,name,peers,files".into(), ("source", _) => format!("magnet:?xt=urn:btih:{}", "1".repeat(40)), (_, Ask::Yes) => "true".into(), (_, Ask::Int | Ask::Float | Ask::Numbers) => "1".into(), (_, Ask::Choice(c)) => c.split('/').next().unwrap().into(), ("cookies", _) => "[]".into(), ("data", _) => "{}".into(), ("ruleDef", _) => "{\"enabled\":false}".into(), ("path" | "dirPath" | "location", _) => "/tmp".into(), ("peers", _) => "127.0.0.1:9".into(), (_, _) => "http://127.0.0.1:1/x".into() })).collect();
        let v = if call.name == "torrent_add" { vec![("filename".into(), format!("magnet:?xt=urn:btih:{}", "2".repeat(40)))] } else { v };
        let up = call.params.iter().any(|p| p.ask == Ask::File && p.must).then(|| ("x.torrent".to_string(), if call.name.contains("Rules") { b"{}".to_vec() } else { file.clone() }));
        match c.call(&call, &v, up) { Ok(Reply::Text(t)) => println!("  ok    {} -> {} characters", call.name, t.len()), Ok(Reply::File { name, data }) => println!("  ok    {} -> {name}, {} bytes", call.name, data.len()), Err(e @ Error::Refused(_)) => { let e = e.to_string(); println!("  said  {} -> {e}", call.name); if e.contains("doesn't know that") || e.contains("ethod n") { unknown.push(call.name) } } Err(e) => { r.is(&format!("{} -> {e}", call.name), false); if matches!(e, Error::Offline(_)) { std::thread::sleep(Duration::from_secs(5)) } } }
    }
    println!("  not known to this version, or nothing by that name: {unknown:?}");
    let raw = if q { c.raw("GET", "transfer/info", "") } else { c.raw("", "session_stats", "{}") }; r.is("a call by hand", matches!(r.ok("raw", raw), Some(Reply::Text(t)) if serde_json::from_str::<Value>(&t).is_ok()));
    r.ok("remove", c.act(&one, &Act::Delete { files: true })); r.is("gone", see().is_none()); r.ok("shut down", c.shut_down());
    let bad = r.bad.into_inner().unwrap(); println!("\n{}", if bad.is_empty() { "Everything works.".into() } else { format!("{} problems:\n  {}", bad.len(), bad.join("\n  ")) }); std::process::exit(!bad.is_empty() as i32)
}
