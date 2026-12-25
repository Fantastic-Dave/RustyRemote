//! Adding torrents, and everything about the server that isn't a torrent.
use crate::{Row, platform, torrent::split, ui::*};
use rustyremote_core::{Add, Kind, client::Api, fmt, metainfo, prefs::{self, Field, How}};
use serde_json::{Map, Value, json};
use std::{cell::{Cell, RefCell}, rc::Rc, time::Duration};

pub fn pick_category(ui: &Rc<Ui>, now: &str, then: impl Fn(&Rc<Ui>, String) + 'static) {
    let cats: Vec<String> = ui.client().map(|c| c.store.lock().unwrap().categories.keys().cloned().collect()).unwrap_or_default(); let mut o = vec!["No category".to_string()]; o.extend(cats.iter().cloned()); o.push("New category…".into());
    let on = if now.is_empty() { Some(0) } else { cats.iter().position(|c| c == now).map(|n| n + 1) }; ui.choose("Category", o, on, move |u, n| if n == 0 { then(u, String::new()) } else if n <= cats.len() { then(u, cats[n - 1].clone()) } else { prompt(u, "New category", "Name", "", "Use it", move |u, v| if !v.is_empty() { then(u, v) }) })
}

// ---- Adding ----
/// Stands for a category that doesn't exist yet.
const NEW: &str = "\u{1}";
pub fn add(ui: &Rc<Ui>, what: &str) {
    let Some(c) = ui.client() else { return ui.say("Add a server first.") }; let q = c.kind() == Kind::Qbittorrent; let (links, path) = if what.starts_with("magnet:") || what.starts_with("http://") || what.starts_with("https://") { (what, "") } else { ("", what) };
    let set = ui.client().map(|c| c.store.lock().unwrap().tags.join(", ")).unwrap_or_default();
    let mut b = vec![bx("links", "Magnet links or addresses, one per line", Is::Lines, links, "magnet:?xt=…"), bx("file", "Choose .torrent files", Is::Button(0), "", ""), bx("path", "Save in", Is::Text, "", "The server's usual folder")];
    if q { let mut o = vec![(String::new(), "No category".to_string())]; o.extend(c.store.lock().unwrap().categories.keys().map(|k| (k.clone(), k.clone()))); o.push((NEW.into(), "New category…".into())); b.push(bx("category", "Category", Is::Pick(o), "", "")) } b.extend([bx("tags", if q { "Tags" } else { "Labels" }, Is::Text, "", if set.is_empty() { "With commas between" } else { &set }), bx("start", "Start right away", Is::Yes, "true", ""), bx("more", "More options", Is::Yes, "false", "")]);
    let f = Form { sub: format!("To {}", c.profile.title()), touch: Some(Box::new(touched)), ..Form::new("Add torrent", "Add", b, send) }; let f = Rc::new(f); ui.start(f.clone()); if !path.is_empty() { load_files(ui, &f, vec![path.into()]) }
}
fn load_files(ui: &Rc<Ui>, f: &Rc<Form>, v: Vec<std::path::PathBuf>) {
    let f = f.clone(); ui.job(true, move || v.into_iter().filter_map(|p| { let ok = std::fs::metadata(&p).is_ok_and(|m| m.len() < 64 << 20); let d = ok.then(|| std::fs::read(&p).ok()).flatten()?; Some((p.file_name()?.to_string_lossy().into_owned(), d)) }).filter(|(_, d)| d.first() == Some(&b'd')).collect::<Vec<_>>(), move |u, got| {
        if got.is_empty() { return u.say("That isn't a .torrent file.") } f.files.borrow_mut().extend(got); list_files(&f); u.fresh()
    })
}
/// Shows the chosen .torrent files; with just one, also what's in it.
fn list_files(f: &Form) {
    let files = f.files.borrow(); let mut b = f.boxes.borrow_mut(); b.retain(|x| !x.key.starts_with("x:") && !x.key.starts_with("f:")); let at = b.iter().position(|x| x.key == "file").map_or(0, |n| n + 1); let mut new = vec![];
    for (n, (name, d)) in files.iter().enumerate() { let m = metainfo::parse(d); let size: u64 = m.iter().flat_map(|m| &m.files).map(|f| f.1).sum(); new.push(bx(&format!("x:{n}"), &m.as_ref().map_or(name.clone(), |m| m.name.clone()), Is::Link, "", &format!("{}. Touch to take it off the list.", fmt::bytes(size)))); if files.len() == 1 && let Some(m) = m && m.files.len() > 1 { for (i, (p, s)) in m.files.iter().enumerate().take(3000) { new.push(bx(&format!("f:{i}"), p.strip_prefix(&format!("{}/", m.name)).unwrap_or(p), Is::Yes, "true", &fmt::bytes(*s))) } } }
    for (n, x) in new.into_iter().enumerate() { b.insert(at + n, x) }
}
fn touched(ui: &Rc<Ui>, f: &Rc<Form>, k: &str) {
    if let Some(n) = k.strip_prefix("x:") { if let Ok(n) = n.parse::<usize>() { if n < f.files.borrow().len() { f.files.borrow_mut().remove(n); } list_files(f); ui.fresh() } return }
    match k {
        "category" if f.get("category") == NEW => { f.set("category", ""); let f = f.clone(); prompt(ui, "New category", "Name", "", "Use it", move |u, v| if !v.is_empty() { if let Some(Box1 { is: Is::Pick(o), .. }) = f.boxes.borrow_mut().iter_mut().find(|b| b.key == "category") { o.insert(1, (v.clone(), v.clone())) } f.set("category", &v); u.show() }) }
        "file" => { let f = f.clone(); ui.files(true, move |u, v| load_files(u, &f, v)) }
        "more" => {
            let q = ui.kind() == Kind::Qbittorrent; let mut b = f.boxes.borrow_mut(); let at = b.iter().position(|x| x.key == "more").unwrap(); if b[at].value != "true" { b.truncate(at + 1); return }
            let pick = |v: &[(&str, &str)]| Is::Pick(v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect());
            b.extend([bx("top", "Top of the queue", Is::Yes, "false", ""), bx("seq", "Download in order", Is::Yes, "false", "")]);
            if q { b.extend([bx("fl", "First and last pieces first", Is::Yes, "false", ""), bx("skip", "Skip checking", Is::Yes, "false", "Only if the files are already complete"), bx("auto", "Management", pick(&[("", "As the server is set"), ("true", "Automatic"), ("false", "Manual")]), "", ""), bx("layout", "Folder layout", pick(&[("", "As the server is set"), ("Original", "As in the torrent"), ("Subfolder", "Always make a folder"), ("NoSubfolder", "Never make a folder")]), "", ""), bx("until", "Stop when", pick(&[("", "As the server is set"), ("None", "Never"), ("MetadataReceived", "Its details are in"), ("FilesChecked", "Its files are checked")]), "", ""), bx("rename", "Name", Is::Text, "", "As in the torrent")]) }
            else { b.extend([bx("priority", "Priority", pick(&[("0", "Normal"), ("1", "High"), ("-1", "Low")]), "0", ""), bx("peers", "Most peers", Is::Number, "", "As the server is set")]) }
            b.extend([bx("dl", "Download limit, KiB/s", Is::Number, "", "No limit"), bx("ul", "Upload limit, KiB/s", Is::Number, "", "No limit"), bx("cookies", "Cookies for the address", Is::Text, "", "name=value; name=value")]);
        }
        _ => (),
    }
}
fn send(ui: &Rc<Ui>, f: &Rc<Form>) {
    let (dl, ul, peers) = match (f.num("dl"), f.num("ul"), f.num("peers")) { (Ok(a), Ok(b), Ok(c)) => (a, b, c), (Err(e), ..) | (_, Err(e), _) | (.., Err(e)) => return ui.say(e) };
    let unwanted: Vec<usize> = f.boxes.borrow().iter().filter(|b| b.value == "false").filter_map(|b| b.key.strip_prefix("f:")?.parse().ok()).collect(); let of = f.boxes.borrow().iter().filter(|b| b.key.starts_with("f:")).count(); if of > 0 && unwanted.len() == of { return ui.say("Leave at least one file on.") }
    let a = Add { links: f.get("links").trim().into(), files: f.files.borrow().clone(), path: f.get("path").trim().into(), category: f.get("category"), tags: split(&f.get("tags")), stopped: !f.yes("start"), top: f.yes("top"), sequential: f.yes("seq"), first_last: f.yes("fl"), skip_check: f.yes("skip"), auto: match f.get("auto").as_str() { "true" => Some(true), "false" => Some(false), _ => None }, rename: f.get("rename"), layout: f.get("layout"), stop_when: f.get("until"), cookies: f.get("cookies").trim().into(), dl_limit: dl * 1024, ul_limit: ul * 1024, priority: f.get("priority").parse().unwrap_or(0), peer_limit: peers, unwanted };
    if a.links.is_empty() && a.files.is_empty() { return ui.say("Paste a link or choose a file first.") } let me = f.clone();
    ui.ask(move |c| { if !a.category.is_empty() && let Api::Q(q) = &c.api && !c.store.lock().unwrap().categories.contains_key(&a.category) { let _ = q.post("torrents/createCategory", &[("category", &a.category), ("savePath", "")]); } c.add(&a) }, move |u, n| { if u.is_top(&me) { u.pop() } u.say(if n == 1 { "Added".to_string() } else { format!("Added {n}") }); u.poke() })
}

// ---- Lists fetched from the server ----
/// A page made of rows that a server call returns.
pub struct Listing<T> { pub title: &'static str, pub extra: &'static str, pub got: RefCell<Option<T>>, pub fetch: fn(&rustyremote_core::Client) -> rustyremote_core::http::Res<T>, pub draw: fn(&T) -> Vec<Row>, pub touch: fn(&Rc<Ui>, &T, &str, bool), pub on_extra: fn(&Rc<Ui>), pub live: bool }
impl<T: Send + 'static> Screen for Listing<T> {
    fn title(&self) -> String { self.title.into() }
    fn extra(&self) -> &'static str { self.extra }
    fn rows(&self, _: &Rc<Ui>, _: usize) -> Vec<Row> { self.got.borrow().as_ref().map_or_else(|| vec![note("Loading…")], |g| (self.draw)(g)) }
    fn load(self: Rc<Self>, ui: &Rc<Ui>, _: usize) { let f = self.fetch; ui.ask(move |c| f(c), move |u, g| { *self.got.borrow_mut() = Some(g); if u.is_top(&self) { u.show() } }) }
    fn tick(self: Rc<Self>, ui: &Rc<Ui>, _: usize) { if self.live { let f = self.fetch; ui.peek(move |c| f(c), move |u, g| { *self.got.borrow_mut() = Some(g); if u.is_top(&self) { u.show() } }) } }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) { if !copies(ui, k) && let Some(g) = &*self.got.borrow() { (self.touch)(ui, g, k, false) } }
    fn menu(self: Rc<Self>, ui: &Rc<Ui>, k: &str) { if let Some(g) = &*self.got.borrow() { (self.touch)(ui, g, k, true) } }
    fn press_extra(self: Rc<Self>, ui: &Rc<Ui>) { (self.on_extra)(ui) }
}
fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
/// Does something on the server, then shows this page afresh.
fn redo(ui: &Rc<Ui>, said: &'static str, f: impl FnOnce(&rustyremote_core::Client) -> rustyremote_core::http::Res<()> + Send + 'static) { ui.ask(f, move |u, _| { u.say(said); let t = u.tab(); u.reload(t); u.poke() }) }

pub fn categories(ui: &Rc<Ui>) {
    fn form(ui: &Rc<Ui>, name: &str, v: &Value) {
        let new = name.is_empty(); let old = name.to_string(); let mut b = vec![if new { bx("n", "Name", Is::Text, "", "films/new makes one inside another") } else { bx("n", "Name", Is::Fact, name, "") }, bx("p", "Save in", Is::Text, s(v, "savePath"), "The usual folder")];
        let own = v["download_path"].as_str(); b.extend([bx("de", "Unfinished files", Is::Pick([("", "As the server is set"), ("true", "In a folder of their own"), ("false", "In the same folder")].map(|(a, b)| (a.into(), b.into())).to_vec()), if own.is_some_and(|x| !x.is_empty()) { "true" } else if v["download_path"] == false { "false" } else { "" }, ""), bx("dp", "Folder for unfinished files", Is::Text, own.unwrap_or(""), "")]);
        ui.push(Rc::new(Form::new(if new { "New category" } else { "Category" }, "Save", b, move |u, f| { let n = if new { f.get("n").trim().to_string() } else { old.clone() }; if n.is_empty() { return u.say("Type a name first.") } let (p, de, dp) = (f.get("p"), f.get("de"), f.get("dp")); u.ask(move |c| { let mut x = vec![("category", n.as_str()), ("savePath", p.trim())]; if !de.is_empty() { x.push(("downloadPathEnabled", &de)); x.push(("downloadPath", dp.trim())) } c.q()?.post(if new { "torrents/createCategory" } else { "torrents/editCategory" }, &x) }, |u, _| { u.pop(); u.poke() }) })))
    }
    ui.push(Rc::new(Listing { title: "Categories", extra: "add", got: Default::default(), live: false, fetch: |c| c.q()?.get("torrents/categories", &[]), draw: |v| { let o: Vec<Row> = v.as_object().into_iter().flatten().map(|(k, x)| Row { menu: true, ..item(k, &**k, s(x, "savePath"), "") }).collect(); if o.is_empty() { vec![note("No categories yet. A category keeps torrents of one kind together, and can have its own folder.")] } else { o } },
        touch: |u, v, k, menu| { let (k, x) = (k.to_string(), v[k].clone()); if !menu { return form(u, &k, &x) } u.choose(&k.clone(), vec!["Change".into(), "Show its torrents".into(), "Remove".into()], None, move |u, n| match n { 0 => form(u, &k, &x), 1 => { u.pop(); u.set_filter(&format!("cat:{k}")) } _ => redo(u, "Removed", move |c| c.q()?.post("torrents/removeCategories", &[("categories", &k)])) }) }, on_extra: |u| form(u, "", &Value::Null) }))
}
pub fn tags(ui: &Rc<Ui>) {
    ui.push(Rc::new(Listing { title: "Tags", extra: "add", got: Default::default(), live: false, fetch: |c| c.q()?.get("torrents/tags", &[]), draw: |v| { let o: Vec<Row> = v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(|t| Row { menu: true, ..item(t, t, "", "") }).collect(); if o.is_empty() { vec![note("No tags yet. A torrent can have any number of them.")] } else { o } },
        touch: |u, _, k, _| { let k = k.to_string(); u.choose(&k.clone(), vec!["Show its torrents".into(), "Delete".into()], None, move |u, n| if n == 0 { u.pop(); u.set_filter(&format!("tag:{k}")) } else { redo(u, "Deleted", move |c| c.q()?.post("torrents/deleteTags", &[("tags", &k)])) }) }, on_extra: |u| prompt(u, "New tags", "With commas between", "", "Add", |u, v| if !v.is_empty() { redo(u, "Added", move |c| c.q()?.post("torrents/createTags", &[("tags", &split(&v).join(","))])) }) }))
}
pub fn groups(ui: &Rc<Ui>) {
    fn form(ui: &Rc<Ui>, v: &Value) {
        let new = v.is_null(); let n = |k: &str| if v[format!("{k}_enabled")] == true { v[k].as_f64().unwrap_or(0.) as i64 } else { 0 }.to_string(); let old = s(v, "name").to_string();
        ui.push(Rc::new(Form::new(if new { "New group" } else { "Bandwidth group" }, "Save", vec![if new { bx("n", "Name", Is::Text, "", "") } else { bx("n", "Name", Is::Fact, &*old, "") }, bx("d", "Download limit, kB/s, 0 for none", Is::Number, n("speed_limit_down"), "0"), bx("u", "Upload limit, kB/s, 0 for none", Is::Number, n("speed_limit_up"), "0"), bx("h", "Follow the global limits too", Is::Yes, if v["honors_session_limits"] == false { "false" } else { "true" }, "")], move |u, f| {
            let (d, up) = match (f.num("d"), f.num("u")) { (Ok(a), Ok(b)) => (a, b), (Err(e), _) | (_, Err(e)) => return u.say(e) }; let n = if new { f.get("n").trim().to_string() } else { old.clone() }; if n.is_empty() { return u.say("Type a name first.") } let p = json!({"name": n, "speed_limit_down": d, "speed_limit_down_enabled": d > 0, "speed_limit_up": up, "speed_limit_up_enabled": up > 0, "honors_session_limits": f.yes("h")}); u.ask(move |c| c.t()?.ask("group_set", p), |u, _| u.pop()) })))
    }
    ui.push(Rc::new(Listing { title: "Bandwidth groups", extra: "add", got: Default::default(), live: false, fetch: |c| Ok(c.t()?.ask("group_get", json!({}))?["group"].take()), draw: |v| { let o: Vec<Row> = v.as_array().into_iter().flatten().enumerate().map(|(n, g)| { let l = |k: &str| if g[format!("{k}_enabled")] == true { format!("{} kB/s", g[k].as_f64().unwrap_or(0.) as i64) } else { "no limit".into() }; item(&n.to_string(), s(g, "name"), format!("↓ {}  ↑ {}", l("speed_limit_down"), l("speed_limit_up")), "") }).collect(); if o.is_empty() { vec![note("No groups yet. Torrents in a group share its speed limits.")] } else { o } }, touch: |u, v, k, _| if let Ok(n) = k.parse::<usize>() { form(u, &v[n]) }, on_extra: |u| form(u, &Value::Null) }))
}

pub fn speeds(ui: &Rc<Ui>) {
    ui.ask(|c| c.limits(), |u, l| { let n = |x: i64| Is::Number.pair((x / 1024).to_string()); let b = |k: &str, t: &str, x: i64| { let (i, v) = n(x); bx(k, t, i, v, "0") };
        u.push(Rc::new(Form::new("Speed limits", "Save", vec![bx("", "KiB/s. 0 is no limit.", Is::Note, "", ""), bx("", "Normally", Is::Head, "", ""), b("a", "Download", l[0]), b("b", "Upload", l[1]), bx("", "In slow mode", Is::Head, "", ""), b("c", "Download", l[2]), b("d", "Upload", l[3])], |u, f| match (f.num("a"), f.num("b"), f.num("c"), f.num("d")) { (Ok(a), Ok(b), Ok(c), Ok(d)) => u.ask(move |x| x.set_limits([a * 1024, b * 1024, c * 1024, d * 1024]), |u, _| { u.pop(); u.say("Limits saved"); u.poke() }), _ => u.say("Limits are whole numbers.") }))) })
}
impl Is { fn pair(self, v: String) -> (Is, String) { (self, v) } }

pub struct Stats { free: Cell<i64> }
impl Stats { pub fn new() -> Self { Stats { free: Cell::new(-1) } } }
impl Default for Stats { fn default() -> Self { Self::new() } }
impl Screen for Stats {
    fn title(&self) -> String { "Statistics".into() }
    fn rows(&self, ui: &Rc<Ui>, _: usize) -> Vec<Row> {
        let Some(c) = ui.client() else { return vec![] }; let st = c.store.lock().unwrap(); let t = &st.totals; let r = |u: u64, d: u64| if d == 0 { "–".to_string() } else { format!("{:.2}", u as f64 / d as f64) }; let n = |f: &str| st.torrents.iter().filter(|t| crate::list::passes(t, f)).count().to_string(); let size: u64 = st.torrents.iter().map(|t| t.size).sum();
        let mut o = vec![head("Now"), fact("Download", fmt::speed(t.dl)), fact("Upload", fmt::speed(t.ul)), fact("Limits", format!("↓ {}  ↑ {}", fmt::limit(t.dl_limit), fmt::limit(t.ul_limit))), fact("Slow mode", if t.slow { "On" } else { "Off" }), head("This session"), fact("Downloaded", fmt::bytes(t.session_dl)), fact("Uploaded", fmt::bytes(t.session_ul)), head("All time"), fact("Downloaded", fmt::bytes(t.ever_dl)), fact("Uploaded", fmt::bytes(t.ever_ul)), fact("Ratio", r(t.ever_ul, t.ever_dl)), head("Torrents"), fact("All", format!("{} ({})", st.torrents.len(), fmt::bytes(size))), fact("Downloading", n("down")), fact("Seeding", n("seed")), fact("Stopped", n("stop")), fact("With errors", n("error")), head("Server"), fact("Version", format!("{} {}", c.kind().name(), t.version)), fact("Address", c.profile.address())];
        if t.free > 0 { o.push(fact("Free space", fmt::bytes(t.free as u64))) } if c.kind() == Kind::Qbittorrent { o.push(fact("Connection", &*t.connection)); o.push(fact("DHT nodes", t.dht.to_string())) } o
    }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) { let _ = self.free.get(); copies(ui, k); }
}

// ---- The server's own settings ----
pub fn settings(ui: &Rc<Ui>) {
    ui.ask(|c| c.settings(), |u, have| { let f = prefs::fields(u.kind(), &have); let mut g: Vec<&'static str> = vec![]; for x in &f { if !g.contains(&x.group) { g.push(x.group) } } u.push(Rc::new(Groups { have: Rc::new(RefCell::new(have)), fields: f, groups: g, find: Default::default() })) })
}
struct Groups { have: Rc<RefCell<Map<String, Value>>>, fields: Vec<Field>, groups: Vec<&'static str>, find: RefCell<String> }
impl Screen for Groups {
    fn title(&self) -> String { "Server settings".into() }
    fn sub(&self, ui: &Rc<Ui>) -> String { ui.client().map(|c| c.profile.title().to_string()).unwrap_or_default() }
    fn rows(&self, _: &Rc<Ui>, _: usize) -> Vec<Row> {
        let mut o = vec![text("find", "Find a setting", &self.find.borrow(), "port, proxy, ratio…")]; let f = self.find.borrow().to_lowercase(); if f.trim().is_empty() { o.extend(self.groups.iter().map(|g| Row { value: self.fields.iter().filter(|f| f.group == *g).count().to_string().into(), ..link(g, *g, "") })); return o }
        o.extend(self.fields.iter().filter(|x| x.label.to_lowercase().contains(f.trim()) || x.key.contains(f.trim())).map(|x| Row { value: x.choices().iter().find(|c| c.0 == x.show(&self.have.borrow().get(&x.key).cloned().unwrap_or_default())).map(|c| c.1.to_string()).unwrap_or_else(|| x.show(&self.have.borrow().get(&x.key).cloned().unwrap_or_default()).chars().take(24).collect()).into(), ..link(x.group, &*x.label, x.group) })); if o.len() == 1 { o.push(note("No setting by that name.")) } o
    }
    fn typed(self: Rc<Self>, ui: &Rc<Ui>, _: &str, t: &str) { *self.find.borrow_mut() = t.into(); ui.show() }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        let Some(g) = self.groups.iter().find(|g| **g == k) else { return }; let fields: Vec<Field> = self.fields.iter().filter(|f| f.group == *g).cloned().collect(); let have = self.have.borrow(); let nil = Value::Null;
        let mut b = vec![]; for f in &fields { let v = have.get(&f.key).unwrap_or(&nil); let t = if f.unit.is_empty() { f.label.clone() } else { format!("{}, {}", f.label, f.unit) }; let c = f.choices(); let now = f.show(v);
            b.push(match f.how { How::Choice(_) => { let mut o: Vec<(String, String)> = c.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(); if !o.iter().any(|x| x.0 == now) { o.push((now.clone(), now.clone())) } bx(&f.key, &t, Is::Pick(o), now, "") } How::Fixed => bx(&f.key, &t, Is::Fact, now, ""), How::Secret => bx(&f.key, &t, Is::Secret, "", "Leave empty to keep it"), How::Lines | How::Json => bx(&f.key, &t, Is::Lines, now, ""), How::Interface => bx(&f.key, &t, Is::Pick(vec![(now.clone(), if now.is_empty() { "Any".into() } else { now.clone() })]), now, ""), _ => match v { Value::Bool(_) => bx(&f.key, &f.label, Is::Yes, now, ""), Value::Number(n) if !n.is_f64() => bx(&f.key, &t, if n.as_i64().is_some_and(|n| n < 0) || f.unit.contains("-1") { Is::Text } else { Is::Number }, now, ""), _ => bx(&f.key, &t, Is::Text, now, "") } }) }
        if *g == "Email and programs" && ui.kind() == Kind::Qbittorrent { b.push(bx("!mail", "Send a test email", Is::Button(0), "", "")) } if *g == "Connection" && ui.kind() == Kind::Transmission { b.push(bx("!port", "Test whether the port is open", Is::Button(0), "", "")) } if fields.iter().any(|f| f.key == "blocklist_url") { b.push(bx("!block", "Download the blocklist again", Is::Button(0), "", "")) } if fields.iter().any(|f| f.key == "web_ui_api_key") { b.extend([bx("!key", "Make a new API key", Is::Button(0), "", ""), bx("!nokey", "Delete the API key", Is::Button(0), "", "")]) }
        drop(have); let me = self.clone(); let iface = fields.iter().find(|f| f.how == How::Interface).map(|f| f.key.clone()); let own_web = *g == "Web interface";
        let form = Rc::new(Form { touch: Some(Box::new(|u, _, k| match k { "!mail" => u.ask(|c| c.q()?.post("app/sendTestEmail", &[]), |u, _| u.say("Sent. Look in the mailbox.")), "!port" => u.ask(|c| c.t()?.ask("port_test", json!({})), |u, v| u.say(if v["port_is_open"] == true { "The port is open." } else { "The port is closed." })), "!block" => u.ask(|c| c.t()?.ask("blocklist_update", json!({})), |u, v| u.say(format!("The blocklist has {} rules.", v["blocklist_size"]))), "!key" => u.confirm("Make a new API key?", "Apps that use the old key stop working until they get the new one.", "Make it", "", |u, _| u.ask(|c| Ok(c.q()?.ask("POST", "app/rotateAPIKey", &[], &[])?.text()), |u, t| { let k = serde_json::from_str::<Value>(&t).ok().and_then(|v| v["apiKey"].as_str().map(String::from)).unwrap_or(t); crate::platform::copy(&k); u.say("The new key is copied.") })), "!nokey" => u.confirm("Delete the API key?", "Apps that use it stop working.", "Delete", "", |u, _| u.ask(|c| c.q()?.post("app/deleteAPIKey", &[]), |u, _| u.say("Deleted"))), _ => () })), ..Form::new(g, "Save", b, move |u, f| {
            let mut m = Map::new(); { let have = me.have.borrow(); for x in &fields { let t = f.get(&x.key); if x.how == How::Fixed || (x.how == How::Secret && t.is_empty()) { continue } let v = have.get(&x.key).cloned().unwrap_or_default(); if x.how != How::Secret && t == x.show(&v) { continue } match x.read(&t, &v) { Ok(n) => { if n != v { m.insert(x.key.clone(), n); } } Err(e) => return u.say(e) } } }
            if ["schedule_from_hour", "schedule_from_min", "schedule_to_hour", "schedule_to_min"].iter().any(|k| m.contains_key(*k)) { for k in ["scheduler_enabled", "schedule_from_hour", "schedule_from_min", "schedule_to_hour", "schedule_to_min"] { if !m.contains_key(k) && let Some(v) = me.have.borrow().get(k) { m.insert(k.into(), v.clone()); } } }
            if m.is_empty() { u.pop(); return u.say("Nothing was changed.") } let me = me.clone(); let go = move |u: &Rc<Ui>| { let n = m.len(); u.ask(move |c| { c.change(&m)?; Ok(m) }, move |u, m| { me.have.borrow_mut().extend(m); u.pop(); u.say(if n == 1 { "1 setting saved".to_string() } else { format!("{n} settings saved") }); u.poke() }) };
            if own_web { u.confirm("Change the web interface?", "This app reaches the server through it. If you change the address, port or password, change them in this app's server settings too.", "Save", "", move |u, _| go(u)) } else { go(u) }
        }) }); ui.push(form.clone());
        if let Some(k) = iface { ui.peek(|c| c.q()?.get("app/networkInterfaceList", &[]), move |u, v| { let mut o = vec![(String::new(), "Any".to_string())]; o.extend(v.as_array().into_iter().flatten().map(|x| (s(x, "value").to_string(), s(x, "name").to_string())).filter(|x| !x.0.is_empty())); { let mut b = form.boxes.borrow_mut(); if let Some(b) = b.iter_mut().find(|b| b.key == k) { if !o.iter().any(|x| x.0 == b.value) { o.push((b.value.clone(), b.value.clone())) } b.is = Is::Pick(o) } } if u.is_top(&form) { u.show() } }) }
    }
}

// ---- Log ----
#[derive(Default)]
pub struct Log { main: RefCell<Vec<(i64, i64, i64, String)>>, peers: RefCell<Vec<(i64, i64, String)>>, level: Cell<i64> }
impl Log { fn get(self: &Rc<Self>, ui: &Rc<Ui>, tab: usize) { let me = self.clone(); let last = if tab == 0 { self.main.borrow().last().map(|x| x.0) } else { self.peers.borrow().last().map(|x| x.0) }.unwrap_or(-1).to_string(); ui.peek(move |c| c.q()?.get(if tab == 0 { "log/main" } else { "log/peers" }, &[("last_known_id", &last)]), move |u, v| { let n = |x: &Value, k: &str| x[k].as_i64().unwrap_or(0); let time = |t: i64| if t > 20_000_000_000 { t / 1000 } else { t }; for x in v.as_array().into_iter().flatten() { if tab == 0 { me.main.borrow_mut().push((n(x, "id"), time(n(x, "timestamp")), n(x, "type"), s(x, "message").into())) } else { me.peers.borrow_mut().push((n(x, "id"), time(n(x, "timestamp")), format!("{} {}{}", s(x, "ip"), if x["blocked"] == true { "was blocked" } else { "was banned" }, if s(x, "reason").is_empty() { String::new() } else { format!(": {}", s(x, "reason")) }))) } } if u.is_top(&me) { u.show() } }) } }
impl Screen for Log {
    fn title(&self) -> String { "Log".into() }
    fn tabs(&self) -> Vec<&'static str> { vec!["Events", "Blocked peers"] }
    fn extra(&self) -> &'static str { "copy" }
    fn load(self: Rc<Self>, ui: &Rc<Ui>, tab: usize) { self.get(ui, tab) }
    fn tick(self: Rc<Self>, ui: &Rc<Ui>, tab: usize) { self.get(ui, tab) }
    fn rows(&self, _: &Rc<Ui>, tab: usize) -> Vec<Row> {
        let mut o = vec![]; if tab == 0 { let l = self.level.get(); o.push(choice("level", "Show", ["Everything", "Warnings and errors", "Errors"][l as usize])); o.extend(self.main.borrow().iter().rev().filter(|x| l == 0 || x.2 >= if l == 1 { 4 } else { 8 }).take(3000).map(|x| Row { tone: match x.2 { 4 => 3, 8 => 4, _ => 0 }, ..item(&format!("copy:{}", x.3), &*x.3, fmt::clock(x.1), "") })) } else { o.extend(self.peers.borrow().iter().rev().take(3000).map(|x| item(&format!("copy:{}", x.2), &*x.2, fmt::clock(x.1), ""))) } if o.len() == (tab == 0) as usize { o.push(note("Nothing here.")) } o
    }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) { if k == "level" { let on = self.level.get() as usize; ui.choose("Show", ["Everything", "Warnings and errors", "Errors"].map(String::from).to_vec(), Some(on), move |u, n| { self.level.set(n as i64); u.fresh() }) } else { copies(ui, k); } }
    fn press_extra(self: Rc<Self>, ui: &Rc<Ui>) { let t = if ui.tab() == 0 { self.main.borrow().iter().map(|x| format!("{} {}", fmt::clock(x.1), x.3)).collect::<Vec<_>>().join("\n") } else { self.peers.borrow().iter().map(|x| format!("{} {}", fmt::clock(x.1), x.2)).collect::<Vec<_>>().join("\n") }; ui.copy(&t) }
}

// ---- Making torrents ----
pub fn creator(ui: &Rc<Ui>) {
    fn new(ui: &Rc<Ui>) {
        ui.push(Rc::new(Form::new("Make a torrent", "Make it", vec![bx("sourcePath", "File or folder on the server", Is::Text, "", "/downloads/my-folder"), bx("torrentFilePath", "Save the .torrent on the server as", Is::Text, "", "Leave empty to only download it"), bx("trackers", "Trackers, one per line, empty lines between tiers", Is::Lines, "", ""), bx("urlSeeds", "Web seeds, one per line", Is::Lines, "", ""), bx("comment", "Comment", Is::Text, "", ""), bx("source", "Source", Is::Text, "", ""), bx("format", "Format", Is::Pick([("hybrid", "Hybrid"), ("v2", "Version 2"), ("v1", "Version 1")].map(|(a, b)| (a.into(), b.into())).to_vec()), "hybrid", ""), bx("pieceSize", "Piece size", Is::Pick(std::iter::once(("0".to_string(), "Automatic".to_string())).chain((14..=28).map(|n| ((1u64 << n).to_string(), fmt::bytes(1 << n)))).collect()), "0", ""), bx("private", "Private", Is::Yes, "false", "Peers only through its trackers"), bx("ignoreDotfiles", "Leave out hidden files", Is::Yes, "true", ""), bx("startSeeding", "Start seeding when done", Is::Yes, "true", "")], |u, f| {
            if f.get("sourcePath").trim().is_empty() { return u.say("Type which file or folder first.") } let mut v = f.values(); for x in &mut v { if x.0 == "trackers" { x.1 = x.1.trim().replace('\n', "|").replace("||", "||") } if x.0 == "urlSeeds" { x.1 = split(&x.1).join("|") } } u.ask(move |c| c.q()?.post("torrentcreator/addTask", &v.iter().filter(|x| !x.1.is_empty()).map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>()), |u, _| { u.pop(); u.say("Started") }) })))
    }
    ui.push(Rc::new(Listing { title: "Torrent creator", extra: "add", got: Default::default(), live: true, fetch: |c| c.q()?.get("torrentcreator/status", &[]), draw: |v| { let o: Vec<Row> = v.as_array().into_iter().flatten().rev().map(|x| { let st = s(x, "status"); let p = x["progress"].as_f64().unwrap_or(0.) as f32 / 100.; Row { menu: true, progress: if st == "Finished" { 1. } else { p }, on: true, tone: if st == "Failed" { 4 } else { 0 }, ..item(s(x, "taskID"), s(x, "sourcePath"), if st == "Failed" { s(x, "errorMessage") } else { st }, if st == "Running" { fmt::percent(p) } else { String::new() }) } }).collect(); if o.is_empty() { vec![note("Makes a .torrent from files that are already on the server.")] } else { o } },
        touch: |u, v, k, _| { let k = k.to_string(); let t = v.as_array().into_iter().flatten().find(|x| s(x, "taskID") == k).cloned().unwrap_or_default(); let done = s(&t, "status") == "Finished"; let mut o = vec!["Remove from this list".to_string()]; if done { o.insert(0, "Save the .torrent file".into()) } let name = format!("{}.torrent", s(&t, "sourcePath").trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("new")); u.choose(&name.clone(), o, None, move |u, n| if done && n == 0 { u.ask(move |c| c.q()?.ask("GET", "torrentcreator/torrentFile", &[("taskID", &k)], &[]), move |u, a| u.keep(name, a.body)) } else { redo(u, "Removed", move |c| c.q()?.post("torrentcreator/deleteTask", &[("taskID", &k)])) }) }, on_extra: new }))
}

// ---- Search ----
#[derive(Default)]
pub struct Search { what: RefCell<String>, category: RefCell<String>, plugin: RefCell<String>, id: Cell<i64>, on: Cell<bool>, found: RefCell<Vec<Value>>, sort: Cell<usize>, clock: slint::Timer, busy: Cell<bool> }
const CATS: [&str; 9] = ["all", "movies", "tv", "music", "games", "anime", "software", "pictures", "books"];
impl Search {
    fn sorted(&self) -> Vec<Value> { let mut v = self.found.borrow().clone(); let n = |x: &Value, k: &str| x[k].as_i64().unwrap_or(-1); match self.sort.get() { 0 => v.sort_by_key(|x| -n(x, "nbSeeders")), 1 => v.sort_by_key(|x| -n(x, "fileSize")), _ => v.sort_by_key(|x| s(x, "fileName").to_lowercase()) } v }
    fn finish(&self) { self.clock.stop(); self.on.set(false) }
    fn go(self: &Rc<Self>, ui: &Rc<Ui>) {
        let (w, c, p) = (self.what.borrow().trim().to_string(), self.category.borrow().clone(), self.plugin.borrow().clone()); if w.is_empty() { return ui.say("Type what to look for first.") } let (c, p) = (if c.is_empty() { "all".into() } else { c }, if p.is_empty() { "enabled".into() } else { p }); let (me, old) = (self.clone(), self.id.get());
        ui.ask(move |x| { let q = x.q()?; if old > 0 { let _ = q.post("search/delete", &[("id", &old.to_string())]); } let a = q.ask("POST", "search/start", &[("pattern", &w), ("category", &c), ("plugins", &p)], &[])?; Ok(serde_json::from_str::<Value>(&a.text()).ok().and_then(|v| v["id"].as_i64()).unwrap_or(0)) }, move |u, id| { me.id.set(id); me.on.set(true); me.found.borrow_mut().clear(); let weak = Rc::downgrade(&me); me.clock.start(slint::TimerMode::Repeated, Duration::from_millis(900), move || if let (Some(u), Some(m)) = (crate::ui::ui(), weak.upgrade()) { m.look(&u) }); u.show() })
    }
    fn look(self: &Rc<Self>, ui: &Rc<Ui>) {
        if self.busy.replace(true) { return } let (me, id, at) = (self.clone(), self.id.get().to_string(), self.found.borrow().len().to_string());
        ui.job(false, { let c = ui.client(); move || c.map(|c| c.q()?.get("search/results", &[("id", &id), ("offset", &at), ("limit", "500")])) }, move |u, r| { me.busy.set(false); match r { Some(Ok(v)) => { let got = v["results"].as_array().cloned().unwrap_or_default(); let none = got.is_empty(); me.found.borrow_mut().extend(got); if s(&v, "status") != "Running" && none { me.finish() } } _ => me.finish() } if u.is_top(&me) { u.show() } })
    }
}
impl Screen for Search {
    fn title(&self) -> String { "Search".into() }
    fn sub(&self, _: &Rc<Ui>) -> String { let n = self.found.borrow().len(); if self.on.get() { format!("Searching… {n} found") } else if self.id.get() > 0 { format!("{n} found") } else { String::new() } }
    fn button(&self) -> String { if self.on.get() { "Stop" } else { "Search" }.into() }
    fn rows(&self, _: &Rc<Ui>, _: usize) -> Vec<Row> {
        let c = self.category.borrow(); let p = self.plugin.borrow(); let mut o = vec![Row { focus: self.id.get() == 0, ..text("what", "Look for", &self.what.borrow(), "") }, choice("cat", "In", &cap(if c.is_empty() { "all" } else { &c })), choice("plugin", "With", match p.as_str() { "" | "enabled" => "All plugins that are on", p => p }), link("plugins", "Search plugins", "Add, remove or turn off")];
        let v = self.sorted(); if !v.is_empty() { o.push(choice("sort", "Sort by", ["Seeds", "Size", "Name"][self.sort.get()])) } else if self.id.get() > 0 && !self.on.get() { o.push(note("Nothing found.")) }
        o.extend(v.iter().take(1500).enumerate().map(|(n, x)| { let k = |k: &str| x[k].as_i64().unwrap_or(-1); let z = |n: i64| if n < 0 { "?".into() } else { n.to_string() }; Row { menu: true, ..item(&format!("r{n}"), s(x, "fileName"), format!("{} seeds  ·  {} leeches  ·  {}", z(k("nbSeeders")), z(k("nbLeechers")), s(x, "siteUrl").trim_start_matches("https://").trim_start_matches("http://")), if k("fileSize") > 0 { fmt::bytes(k("fileSize") as u64) } else { String::new() }) } })); o
    }
    fn typed(self: Rc<Self>, _: &Rc<Ui>, _: &str, t: &str) { *self.what.borrow_mut() = t.into() }
    fn press(self: Rc<Self>, ui: &Rc<Ui>) { if self.on.get() { let id = self.id.get().to_string(); self.finish(); ui.ask(move |c| c.q()?.post("search/stop", &[("id", &id)]), |u, _| u.show()) } else { self.go(ui) } }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        match k {
            "cat" => { let on = CATS.iter().position(|c| *c == *self.category.borrow()).or(Some(0)); ui.choose("In", CATS.iter().map(|c| cap(c)).collect(), on, move |u, n| { *self.category.borrow_mut() = CATS[n].into(); u.show() }) }
            "plugin" => ui.ask(|c| c.q()?.get("search/plugins", &[]), move |u, v| { let mut o = vec![("enabled".to_string(), "All plugins that are on".to_string()), ("all".into(), "Every plugin".into())]; o.extend(v.as_array().into_iter().flatten().filter(|p| p["enabled"] == true).map(|p| (s(p, "name").to_string(), s(p, "fullName").to_string()))); u.choose("With", o.iter().map(|x| x.1.clone()).collect(), None, move |u, n| { *self.plugin.borrow_mut() = o[n].0.clone(); u.show() }) }),
            "plugins" => plugins(ui), "sort" => ui.choose("Sort by", ["Seeds", "Size", "Name"].map(String::from).to_vec(), Some(self.sort.get()), move |u, n| { self.sort.set(n); u.show() }), k => self.menu(ui, k),
        }
    }
    fn menu(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        let Some(x) = k.strip_prefix('r').and_then(|n| n.parse::<usize>().ok()).and_then(|n| self.sorted().get(n).cloned()) else { return }; let engine = s(&x, "engineName").to_string(); let url = s(&x, "fileUrl").to_string();
        let title = s(&x, "fileName").to_string(); ui.choose(&title, ["Add to the server", "Add with options", "Open its page", "Copy link"].map(String::from).to_vec(), None, move |u, n| match n { 0 => u.ask(move |c| if !url.starts_with("magnet:") && !engine.is_empty() { c.q()?.post("search/downloadTorrent", &[("torrentUrl", &url), ("pluginName", &engine)]) } else { c.add(&Add { links: url, ..Default::default() }).map(|_| ()) }, |u, _| { u.say("Added"); u.poke() }), 1 => add(u, &url), 2 => platform::open_url(s(&x, "descrLink")), _ => u.copy(&url) })
    }
}
fn cap(t: &str) -> String { if t == "tv" { return "TV".into() } let mut c = t.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }
fn plugins(ui: &Rc<Ui>) {
    ui.push(Rc::new(Listing { title: "Search plugins", extra: "add", got: Default::default(), live: false, fetch: |c| c.q()?.get("search/plugins", &[]), draw: |v| { let mut o: Vec<Row> = v.as_array().into_iter().flatten().map(|p| item(s(p, "name"), s(p, "fullName"), format!("{}  ·  version {}", s(p, "url"), s(p, "version")), if p["enabled"] == true { "On" } else { "Off" })).collect(); if o.is_empty() { o.push(note("No plugins yet. Add one by its web address; qBittorrent also needs Python on the server.")) } else { o.push(button("!update", "Update all", 0)) } o },
        touch: |u, v, k, _| { if k == "!update" { return redo(u, "Updating. This can take a minute.", |c| c.q()?.post("search/updatePlugins", &[])) } let on = v.as_array().into_iter().flatten().any(|p| s(p, "name") == k && p["enabled"] == true); let k = k.to_string(); u.choose(&k.clone(), vec![if on { "Turn off" } else { "Turn on" }.into(), "Remove".into()], None, move |u, n| redo(u, "Done", move |c| if n == 0 { c.q()?.post("search/enablePlugin", &[("names", &k), ("enable", if on { "false" } else { "true" })]) } else { c.q()?.post("search/uninstallPlugin", &[("names", &k)]) })) }, on_extra: |u| prompt(u, "Add a plugin", "Web address of the .py file", "", "Add", |u, v| if !v.is_empty() { redo(u, "Adding. Open this page again in a moment.", move |c| c.q()?.post("search/installPlugin", &[("sources", &v)])) }) }))
}

// ---- RSS ----
#[derive(Default)]
pub struct Rss { feeds: RefCell<Option<Value>>, rules: RefCell<Option<Value>> }
/// Feeds and folders in one line: path, depth, and the feed itself (nothing for a folder).
fn flatten(v: &Value, at: &str, deep: usize, o: &mut Vec<(String, String, usize, Option<Value>)>) { for (k, x) in v.as_object().into_iter().flatten() { let p = if at.is_empty() { k.clone() } else { format!("{at}\\{k}") }; if x["url"].is_string() || x["uid"].is_string() { o.push((p, k.clone(), deep, Some(x.clone()))) } else { o.push((p.clone(), k.clone(), deep, None)); flatten(x, &p, deep + 1, o) } } }
fn feeds(v: &Value) -> Vec<(String, String, usize, Option<Value>)> { let mut o = vec![]; flatten(v, "", 0, &mut o); o }
impl Screen for Rss {
    fn title(&self) -> String { "RSS".into() }
    fn tabs(&self) -> Vec<&'static str> { vec!["Feeds", "Download rules"] }
    fn extra(&self) -> &'static str { "add" }
    fn load(self: Rc<Self>, ui: &Rc<Ui>, tab: usize) { if tab == 0 { ui.ask(|c| c.q()?.get("rss/items", &[("withData", "true")]), move |u, v| { *self.feeds.borrow_mut() = Some(v); if u.is_top(&self) { u.show() } }) } else { ui.ask(|c| c.q()?.get("rss/rules", &[]), move |u, v| { *self.rules.borrow_mut() = Some(v); if u.is_top(&self) { u.show() } }) } }
    fn rows(&self, _: &Rc<Ui>, tab: usize) -> Vec<Row> {
        if tab == 1 { let g = self.rules.borrow(); let Some(v) = &*g else { return vec![note("Loading…")] }; let mut o: Vec<Row> = v.as_object().into_iter().flatten().map(|(k, r)| Row { menu: true, ..item(k, &**k, if s(r, "mustContain").is_empty() { "Any article".to_string() } else { format!("Contains “{}”", s(r, "mustContain")) }, if r["enabled"] == true { "On" } else { "Off" }) }).collect(); if o.is_empty() { o.push(note("No rules yet. A rule downloads new articles that match it.")) } o.extend([head("Move rules between servers"), button("!out", "Save all rules to a file", 0), button("!in", "Load rules from a file", 0)]); return o }
        let g = self.feeds.borrow(); let Some(v) = &*g else { return vec![note("Loading…")] }; let l = feeds(v); if l.is_empty() { return vec![note("No feeds yet. If they stay empty, check that fetching feeds is on under Server settings, RSS.")] } let mut o = vec![button("!all", "Refresh all", 0)];
        o.extend(l.iter().map(|(p, n, d, f)| { let new = |f: &Value| f["articles"].as_array().map_or(0, |a| a.iter().filter(|a| a["isRead"] != true).count()); let pad = "    ".repeat(*d); match f { Some(f) => Row { menu: true, tone: if f["hasError"] == true { 4 } else { 0 }, ..item(p, format!("{pad}{}", if s(f, "title").is_empty() { n } else { s(f, "title") }), if f["hasError"] == true { "Couldn't be fetched" } else if f["isLoading"] == true { "Refreshing" } else { "" }, match new(f) { 0 => String::new(), n => format!("{n} new") }) }, None => Row { menu: true, ..item(p, format!("{pad}{n}"), "Folder", "") } } })); o
    }
    fn press_extra(self: Rc<Self>, ui: &Rc<Ui>) {
        if ui.tab() == 1 { return prompt(ui, "New rule", "Name", "", "Next", |u, n| if !n.is_empty() { rule(u, n, json!({"enabled": true, "mustContain": "", "mustNotContain": "", "useRegex": false, "episodeFilter": "", "smartFilter": false, "affectedFeeds": [], "ignoreDays": 0, "addPaused": null, "assignedCategory": "", "savePath": ""})) }) }
        ui.choose("Add", vec!["A feed".into(), "A folder".into()], None, |u, n| if n == 0 { u.push(Rc::new(Form::new("Add a feed", "Add", vec![bx("u", "Address", Is::Text, "", "https://"), bx("p", "Name", Is::Text, "", "folder\\name puts it in a folder")], |u, f| { let (a, p) = (f.get("u").trim().to_string(), f.get("p").trim().to_string()); if a.is_empty() { return u.say("Type an address first.") } u.ask(move |c| c.q()?.post("rss/addFeed", &[("url", &a), ("path", &p)]), |u, _| u.pop()) }))) } else { prompt(u, "Add a folder", "Name", "", "Add", |u, v| if !v.is_empty() { redo(u, "Added", move |c| c.q()?.post("rss/addFolder", &[("path", &v)])) }) })
    }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        match k { "!all" => return ui.ask(|c| c.q()?.post("rss/refreshItem", &[("itemPath", "")]), |u, _| u.say("Refreshing. Open this page again in a moment.")), "!out" => return ui.ask(|c| c.q()?.get("rss/rules", &[]), |u, v| u.keep("rss-rules.json".into(), serde_json::to_vec_pretty(&v).unwrap())), "!in" => return ui.files(false, |u, v| { let Some(m) = std::fs::read(&v[0]).ok().and_then(|b| serde_json::from_slice::<Map<String, Value>>(&b).ok()).filter(|m| m.values().all(|v| v.is_object())) else { return u.say("That file doesn't hold rules.") }; redo(u, "Rules loaded", move |c| { for (n, r) in &m { c.q()?.post("rss/setRule", &[("ruleName", n), ("ruleDef", &r.to_string())])? } Ok(()) }) }), _ => () }
        if ui.tab() == 1 { let r = self.rules.borrow().as_ref().map(|v| v[k].clone()).unwrap_or_default(); return rule(ui, k.into(), r) }
        let f = self.feeds.borrow().as_ref().and_then(|v| feeds(v).into_iter().find(|x| x.0 == k)); match f { Some((p, n, _, Some(f))) => ui.push(Rc::new(Articles { path: p, name: if s(&f, "title").is_empty() { n } else { s(&f, "title").into() }, list: RefCell::new(f["articles"].as_array().cloned().unwrap_or_default()) })), Some(_) => self.menu(ui, k), None => () }
    }
    fn menu(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        let k = k.to_string();
        if ui.tab() == 1 { return ui.choose(&k.clone(), ["Change", "Show what it matches", "Copy", "Rename", "Remove"].map(String::from).to_vec(), None, move |u, n| match n { 0 => self.tap(u, &k), 1 => u.ask(move |c| c.q()?.get("rss/matchingArticles", &[("ruleName", &k)]), |u, v| { let mut o = vec![]; for (f, a) in v.as_object().into_iter().flatten() { o.push(head(&**f)); o.extend(a.as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(|x| item(&format!("copy:{x}"), x, "", ""))) } if o.is_empty() { o.push(note("Nothing in the feeds matches right now.")) } u.push(Rc::new(crate::pages::Fixed { title: "Matches".into(), rows: o })) }), 2 | 3 => prompt(u, if n == 2 { "Copy rule" } else { "Rename rule" }, "New name", &k.clone(), "Save", move |u, v| if !v.is_empty() && v != k { let k = k.clone(); let r = self.rules.borrow().as_ref().map(|x| x[&k].to_string()).unwrap_or_default(); redo(u, "Saved", move |c| if n == 2 { c.q()?.post("rss/setRule", &[("ruleName", &v), ("ruleDef", &r)]) } else { c.q()?.post("rss/renameRule", &[("ruleName", &k), ("newRuleName", &v)]) }) }), _ => redo(u, "Removed", move |c| c.q()?.post("rss/removeRule", &[("ruleName", &k)])) }) }
        let feed = self.feeds.borrow().as_ref().and_then(|v| feeds(v).into_iter().find(|x| x.0 == k)).and_then(|x| x.3); let mut o = ["Refresh", "Mark all as read", "Rename or move", "Remove"].map(String::from).to_vec(); if feed.is_some() { o.extend(["Change address".into(), "Copy address".into(), "How often to refresh".into()]) } let url = feed.as_ref().map(|f| s(f, "url").to_string()).unwrap_or_default();
        ui.choose(&k.clone(), o, None, move |u, n| match n {
            0 => redo(u, "Refreshing", move |c| c.q()?.post("rss/refreshItem", &[("itemPath", &k)])), 1 => redo(u, "Marked as read", move |c| c.q()?.post("rss/markAsRead", &[("itemPath", &k)])), 2 => prompt(u, "Rename or move", "folder\\name", &k.clone(), "Save", move |u, v| if !v.is_empty() && v != k { let k = k.clone(); redo(u, "Saved", move |c| c.q()?.post("rss/moveItem", &[("itemPath", &k), ("destPath", &v)])) }),
            3 => u.confirm("Remove this?", &k.clone(), "Remove", "", move |u, _| redo(u, "Removed", move |c| c.q()?.post("rss/removeItem", &[("path", &k)]))), 4 => prompt(u, "Change address", "Address", &url, "Save", move |u, v| if !v.is_empty() { let k = k.clone(); redo(u, "Saved", move |c| c.q()?.post("rss/setFeedURL", &[("path", &k), ("url", &v)])) }), 5 => u.copy(&url),
            _ => prompt(u, "How often to refresh", "Minutes, 0 for the server's setting", "0", "Save", move |u, v| { let Ok(m) = v.parse::<i64>() else { return u.say("Type a whole number.") }; let k = k.clone(); redo(u, "Saved", move |c| c.q()?.post("rss/setFeedRefreshInterval", &[("path", &k), ("refreshInterval", &(m * 60).to_string())])) }),
        })
    }
}
struct Articles { path: String, name: String, list: RefCell<Vec<Value>> }
impl Screen for Articles {
    fn title(&self) -> String { self.name.clone() }
    fn rows(&self, _: &Rc<Ui>, _: usize) -> Vec<Row> { let l = self.list.borrow(); if l.is_empty() { return vec![note("No articles.")] } l.iter().enumerate().map(|(n, a)| Row { menu: true, ..item(&n.to_string(), s(a, "title"), s(a, "date"), if a["isRead"] == true { "" } else { "New" }) }).collect() }
    fn menu(self: Rc<Self>, ui: &Rc<Ui>, k: &str) { self.tap(ui, k) }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        let Some((n, a)) = k.parse::<usize>().ok().and_then(|n| self.list.borrow().get(n).cloned().map(|a| (n, a))) else { return }; let url = if s(&a, "torrentURL").is_empty() { s(&a, "link") } else { s(&a, "torrentURL") }.to_string(); let (p, id) = (self.path.clone(), s(&a, "id").to_string()); if a["isRead"] != true { self.list.borrow_mut()[n]["isRead"] = true.into(); ui.peek(move |c| c.q()?.post("rss/markAsRead", &[("itemPath", &p), ("articleId", &id)]), |_, _| ()); ui.show() }
        let title = s(&a, "title").to_string(); ui.choose(&title, ["Add to the server", "Add with options", "Open its page", "Copy link", "Read the description"].map(String::from).to_vec(), None, move |u, x| match x { 0 => u.ask(move |c| c.add(&Add { links: url, ..Default::default() }), |u, _| { u.say("Added"); u.poke() }), 1 => add(u, &url), 2 => platform::open_url(s(&a, "link")), 3 => u.copy(&url), _ => u.push(Rc::new(crate::pages::Fixed { title: s(&a, "title").into(), rows: vec![note(plain(s(&a, "description")))] })) })
    }
}
/// Web page text without the tags.
fn plain(h: &str) -> String { let mut o = String::new(); let mut tag = false; for c in h.chars() { match c { '<' => tag = true, '>' => { tag = false; if !o.ends_with([' ', '\n']) { o.push(' ') } } c if !tag => o.push(c), _ => () } } let o = o.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&"); if o.trim().is_empty() { "There's no description.".into() } else { o.trim().into() } }
fn rule(ui: &Rc<Ui>, name: String, r: Value) {
    ui.ask(|c| c.q()?.get("rss/items", &[("withData", "false")]), move |u, v| {
        let on: Vec<&str> = r["affectedFeeds"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect(); let y = |k: &str| if r[k] == true { "true" } else { "false" }; let p = &r["torrentParams"]; let cat = if p["category"].is_string() { s(p, "category") } else { s(&r, "assignedCategory") }; let dir = if p["save_path"].is_string() { s(p, "save_path") } else { s(&r, "savePath") }; let stop = if p["stopped"].is_boolean() { &p["stopped"] } else { &r["addPaused"] };
        let mut b = vec![bx("enabled", "On", Is::Yes, y("enabled"), ""), bx("mustContain", "Must contain", Is::Text, s(&r, "mustContain"), "Words, * and ? as wildcards, | for or"), bx("mustNotContain", "Must not contain", Is::Text, s(&r, "mustNotContain"), ""), bx("useRegex", "These are regular expressions", Is::Yes, y("useRegex"), ""), bx("episodeFilter", "Episodes", Is::Text, s(&r, "episodeFilter"), "1x2;8-15;5;30-;"), bx("smartFilter", "Skip episodes already downloaded", Is::Yes, y("smartFilter"), ""), bx("ignoreDays", "After a match, wait this many days", Is::Number, r["ignoreDays"].as_i64().unwrap_or(0).to_string(), "0"), bx("cat", "Category", Is::Text, cat, "None"), bx("dir", "Save in", Is::Text, dir, "The usual folder"), bx("stop", "Start right away", Is::Pick([("", "As the server is set"), ("false", "Yes"), ("true", "No")].map(|(a, b)| (a.into(), b.into())).to_vec()), match stop { Value::Bool(true) => "true", Value::Bool(false) => "false", _ => "" }, ""), bx("", "For these feeds", Is::Head, "", "")];
        let l: Vec<(String, String)> = feeds(&v).into_iter().filter_map(|(_, n, _, f)| f.map(|f| (n, s(&f, "url").to_string()))).collect(); if l.is_empty() { b.push(bx("", "There are no feeds yet.", Is::Note, "", "")) } for (n, url) in l { b.push(bx(&format!("feed:{url}"), &n, Is::Yes, if on.contains(&url.as_str()) { "true" } else { "false" }, "")) }
        let (r, n) = (r.clone(), name.clone()); u.push(Rc::new(Form { sub: name, ..Form::new("Download rule", "Save", b, move |u, f| {
            let Ok(days) = f.num("ignoreDays") else { return u.say("The days are a whole number.") }; let mut d = r.clone(); for k in ["enabled", "useRegex", "smartFilter"] { d[k] = f.yes(k).into() } for k in ["mustContain", "mustNotContain", "episodeFilter"] { d[k] = f.get(k).into() } d["ignoreDays"] = days.into(); let stop: Value = match f.get("stop").as_str() { "true" => true.into(), "false" => false.into(), _ => Value::Null };
            // Older versions read the first three, newer ones the second.
            d["assignedCategory"] = f.get("cat").into(); d["savePath"] = f.get("dir").into(); d["addPaused"] = stop.clone(); if d["torrentParams"].is_object() { d["torrentParams"]["category"] = f.get("cat").into(); d["torrentParams"]["save_path"] = f.get("dir").into(); if stop.is_null() { if let Some(m) = d["torrentParams"].as_object_mut() { m.shift_remove("stopped"); } } else { d["torrentParams"]["stopped"] = stop } }
            d["affectedFeeds"] = f.values().iter().filter(|x| x.1 == "true").filter_map(|x| x.0.strip_prefix("feed:")).collect::<Vec<_>>().into(); let n = n.clone(); u.ask(move |c| c.q()?.post("rss/setRule", &[("ruleName", &n), ("ruleDef", &d.to_string())]), |u, _| { u.pop(); u.say("Rule saved") })
        }) }))
    })
}
