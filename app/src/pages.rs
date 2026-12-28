//! Tools, this app's own settings, its servers, updates, and the page that offers every API call.
use crate::{Row, VERSION, platform, server, ui::*};
use rustyremote_core::{Kind, Reply, catalogue::{self, Ask, Call}, client::Client, config::Profile, fmt, update};
use std::{cell::RefCell, rc::Rc, sync::{Arc, atomic::{AtomicU32, Ordering::Relaxed}}, time::Duration};

/// A page that never changes.
pub struct Fixed { pub title: String, pub rows: Vec<Row> }
impl Screen for Fixed { fn title(&self) -> String { self.title.clone() } fn rows(&self, _: &Rc<Ui>, _: usize) -> Vec<Row> { self.rows.clone() } fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) { copies(ui, k); } }

pub struct Tools;
impl Screen for Tools {
    fn title(&self) -> String { "Tools and settings".into() }
    fn rows(&self, ui: &Rc<Ui>, _: usize) -> Vec<Row> {
        let mut o = vec![];
        if let Some(c) = ui.client() {
            o.push(head(c.profile.title())); let q = c.kind() == Kind::Qbittorrent;
            if q { o.extend([link("search", "Search", "Look for torrents through plugins"), link("rss", "RSS", "Feeds and download rules"), link("categories", "Categories", ""), link("tags", "Tags", ""), link("creator", "Torrent creator", "Make a .torrent from files on the server"), link("log", "Log", "")]) } else { o.push(link("groups", "Bandwidth groups", "Speed limits shared by several torrents")) }
            o.extend([link("speeds", "Speed limits", "Normal and slow mode"), link("stats", "Statistics", ""), link("space", "Free space in a folder", ""), link("settings", "Server settings", format!("Everything {} can be set to", c.kind().name())), link("api", "API explorer", format!("Send any request {} understands", c.kind().name())), link("shutdown", format!("Shut {} down", c.kind().name()), "")]);
        }
        o.extend([head("This app"), link("servers", "Servers", ""), link("app", "Settings", "Look, refresh, updates")]); o
    }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        match k {
            "search" => ui.push(Rc::new(server::Search::default())), "rss" => ui.push(Rc::new(server::Rss::default())), "categories" => server::categories(ui), "tags" => server::tags(ui), "creator" => server::creator(ui), "log" => ui.push(Rc::new(server::Log::default())), "groups" => server::groups(ui), "speeds" => server::speeds(ui), "stats" => ui.push(Rc::new(server::Stats::new())), "settings" => server::settings(ui),
            "space" => prompt(ui, "Free space", "Folder on the server", "", "Look", |u, p| if !p.is_empty() { u.ask(move |c| c.free(&p), |u, n| u.say(if n < 0 { "That folder doesn't exist.".to_string() } else { format!("{} free", fmt::bytes(n as u64)) })) }),
            "api" => ui.push(Rc::new(Calls { kind: ui.kind(), find: Default::default() })), "servers" => ui.push(Rc::new(Servers)), "app" => ui.push(Rc::new(Own)),
            "shutdown" => { let n = ui.kind().name(); ui.confirm(&format!("Shut {n} down?"), "All transfers stop. It can only be started again on the server itself.", "Shut down", "", |u, _| u.ask(|c| c.shut_down(), |u, _| u.say("It's shutting down"))) } _ => (),
        }
    }
}

// ---- Servers ----
pub struct Servers;
impl Screen for Servers {
    fn title(&self) -> String { "Servers".into() }
    fn extra(&self) -> &'static str { "add" }
    fn press_extra(self: Rc<Self>, ui: &Rc<Ui>) { server_form(ui, blank_server(ui)) }
    fn rows(&self, ui: &Rc<Ui>, _: usize) -> Vec<Row> { let s = ui.set.borrow(); if s.profiles.is_empty() { return vec![note("No servers yet."), button("!new", "Add a server", 1)] } let now = ui.client().map(|c| c.profile.id); s.profiles.iter().map(|p| Row { menu: true, tone: 0, ..item(&p.id.to_string(), p.title(), format!("{} at {}", p.kind.name(), p.address()), if Some(p.id) == now { "In use" } else { "" }) }).collect() }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) { if k == "!new" { return self.press_extra(ui) } if let Ok(id) = k.parse() { ui.switch(id); ui.show() } }
    fn menu(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        let Some(p) = k.parse::<u64>().ok().and_then(|id| ui.set.borrow().profiles.iter().find(|p| p.id == id).cloned()) else { return };
        ui.choose(p.title(), ["Use", "Change", "Copy", "Move up", "Open its web page", "Remove"].map(String::from).to_vec(), None, { let p = p.clone(); move |u, n| match n { 0 => u.switch(p.id), 1 => server_form(u, p), 2 => { let mut q = p; q.id = blank_server(u).id; q.name = format!("{} copy", q.title()); server_form(u, q) } 3 => { { let mut s = u.set.borrow_mut(); if let Some(i) = s.profiles.iter().position(|x| x.id == p.id).filter(|i| *i > 0) { s.profiles.swap(i, i - 1) } } u.save(); u.switch(u.client().map_or(0, |c| c.profile.id)); u.show() } 4 => platform::open_url(&if p.kind == Kind::Transmission { format!("{}/transmission/web/", p.address()) } else { p.address() }), _ => u.confirm("Remove this server?", "Only from this app. Nothing changes on the server.", "Remove", "", move |u, _| { u.drop_server(p.id); u.show() }) } })
    }
}
pub fn blank_server(ui: &Ui) -> Profile { Profile { id: ui.set.borrow().profiles.iter().map(|p| p.id).max().unwrap_or(0) + 1, ..Default::default() } }
fn read_server(f: &Form, old: &Profile) -> Result<Profile, String> {
    let kind = if f.get("kind") == "t" { Kind::Transmission } else { Kind::Qbittorrent };
    let mut p = Profile { kind, name: f.get("name").trim().into(), host: f.get("host"), https: f.yes("https"), path: f.get("path").trim().into(), user: f.get("user").trim().into(), pass: f.get("pass"), api_key: if kind == Kind::Qbittorrent { f.get("key").trim().into() } else { String::new() }, trust_all: f.yes("trust"), headers: f.get("headers"), ..old.clone() };
    let port = f.get("port"); p.port = if port.trim().is_empty() { kind.port() } else { port.trim().parse().map_err(|_| "The port is a number up to 65535.")? }; p.tidy(); if p.host.is_empty() { return Err("Type the server's address first.".into()) } if p.host.contains(' ') { return Err("An address has no spaces in it.".into()) } Ok(p)
}
pub fn server_form(ui: &Rc<Ui>, p: Profile) {
    let new = !ui.set.borrow().profiles.iter().any(|x| x.id == p.id); let q = p.kind == Kind::Qbittorrent; let more = !p.path.is_empty() || p.trust_all || !p.headers.is_empty() || !p.api_key.is_empty(); let yes = |b: bool| if b { "true" } else { "false" };
    let kinds = Is::Pick(vec![("q".into(), "qBittorrent".into()), ("t".into(), "Transmission".into())]); let mut b = vec![bx("kind", "Kind", kinds, if q { "q" } else { "t" }, ""), bx("host", "Address", Is::Text, &*p.host, "192.168.1.10 or nas.example.com"), bx("port", "Port", Is::Number, p.port.to_string(), ""), bx("user", "User name", Is::Text, &*p.user, "Empty if there's none"), bx("pass", "Password", Is::Secret, &*p.pass, ""), bx("name", "Name in this app", Is::Text, &*p.name, "Seedbox, NAS…"), bx("https", "HTTPS", Is::Yes, yes(p.https), ""), bx("more", "More options", Is::Yes, yes(more), "")];
    let extra = { let p = p.clone(); move |q: bool| { let mut v = vec![bx("path", "Path, if it's behind a proxy", Is::Text, &*p.path, if q { "qbittorrent" } else { "transmission/rpc" })]; if q { v.push(bx("key", "API key, instead of a password (5.2 and later)", Is::Secret, &*p.api_key, "")) } v.extend([bx("trust", "Trust any certificate", Is::Yes, if p.trust_all { "true" } else { "false" }, "For a certificate you made yourself. Someone in between could then read your password."), bx("headers", "Extra headers, one per line", Is::Lines, &*p.headers, "Name: value")]); v } }; if more { b.extend(extra(q)) }
    let (p1, p2) = (p.clone(), p.clone());
    let mut f = Form::new(if new { "Add a server" } else { "Change server" }, if new { "Connect" } else { "Save" }, b, move |u, f| {
        let p = match read_server(f, &p1) { Ok(p) => p, Err(e) => return u.say(e) }; let try_it = p.clone(); let me = f.clone();
        u.job(true, move || { let c = Client::new(&try_it); c.login().map(|_| c.version()) }, move |u, r| match r { Ok(v) => { u.put_server(p.clone()); if u.is_top(&me) { u.pop() } u.say(format!("Connected to {} {v}", p.kind.name())); if !u.wide() { while u.has_page() { u.pop() } } } Err(e) => { let p = p.clone(); let me = me.clone(); u.confirm("It didn't connect", &e.to_string(), "Save anyway", "", move |u, _| { u.put_server(p); if u.is_top(&me) { u.pop() } }); u.app(|a| a.set_dialog_danger(false)) } })
    });
    f.touch = Some(Box::new(move |u, f, k| match k {
        "kind" => { let q = f.get("kind") == "q"; let other = if q { Kind::Transmission } else { Kind::Qbittorrent }; if f.get("port") == other.port().to_string() { f.set("port", &(if q { 8080 } else { 9091 }).to_string()); } if f.yes("more") { let mut b = f.boxes.borrow_mut(); let at = b.iter().position(|b| b.key == "more").unwrap(); b.truncate(at + 1); b.extend(extra(q)) } u.fresh() }
        "more" => { let on = f.yes("more"); let q = f.get("kind") == "q"; let mut b = f.boxes.borrow_mut(); let at = b.iter().position(|b| b.key == "more").unwrap(); b.truncate(at + 1); if on { b.extend(extra(q)) } }
        _ => (),
    }));
    if !new { f.extra = "bin"; f.on_extra = Some(Box::new(move |u, _| { let id = p2.id; u.confirm("Remove this server?", "Only from this app. Nothing changes on the server.", "Remove", "", move |u, _| { u.drop_server(id); u.pop() }) })) }
    ui.push(Rc::new(f))
}

// ---- This app ----
struct Own;
const PALETTES: [&str; 6] = ["Steel", "Midnight", "Rust", "Forest", "Dusk", "High contrast"];
const LAYOUTS: [(&str, &str); 6] = [("Standard", "Two lines for each torrent on a phone. On a computer, a dashboard in the manner of VueTorrent."), ("Compact", "One narrow line for each torrent, to see as many as possible."), ("Cards", "A card for each torrent, side by side where there's room."), ("Detailed", "Ratio, peers, tags and a thick progress bar for each torrent."), ("Classic", "Like qBittorrent itself: a table with the details below it. On a phone it looks like Detailed."), ("Table", "One line for each torrent with columns to sort by. On a phone it looks like Standard.")];
const PACE: [u64; 7] = [1, 2, 3, 5, 10, 30, 60];
impl Screen for Own {
    fn title(&self) -> String { "Settings".into() }
    fn rows(&self, ui: &Rc<Ui>, _: usize) -> Vec<Row> {
        let s = ui.set.borrow(); let mut o = vec![head("Look"), choice("theme", "Theme", ["Like the system", "Day", "Night"][s.theme.clamp(0, 2) as usize]), choice("palette", "Colours", PALETTES[s.palette.clamp(0, 5) as usize]), flip("by-server", "Colour by kind of server", "Blue for qBittorrent, red for Transmission. Off, the theme's own colour is used everywhere.", s.by_server), choice("layout", "Layout", LAYOUTS[s.layout.clamp(0, 5) as usize].0), note(LAYOUTS[s.layout.clamp(0, 5) as usize].1)];
        o.extend([head("Refresh"), choice("pace", "Ask the server for news", &pace(s.every)), note("Only while the app is on the screen. A longer pause saves battery and data."), head("Updates")]);
        let news = ui.news.borrow(); o.push(fact("This version", VERSION)); match &*news { Some(n) => { o.push(fact("Newest", format!("{}{}", n.version, if n.untested { ", untested" } else { "" }))); o.push(if ui.fetching.get() { Row { progress: ui.app(|a| a.get_page_progress()).max(0.), on: true, ..item("", "Downloading…", "", fmt::bytes(n.size)) } } else { button("get", "Download and install", 1) }); if !n.notes.is_empty() { o.push(note(n.notes.replace("**", "").replace("## ", "").replace("`", ""))) } } None => o.push(button("look", "Look for an update", 0)) }
        o.extend([flip("auto", "Look once a day", "Asks GitHub. Off, the app talks to your servers only.", s.auto_update), flip("untested", "Include untested versions", "", s.untested), head("About"), link("home", "Rusty Remote on GitHub", "Source code, releases and problems"), note("Free software under the GPL, version 3. An independent project, not made by the qBittorrent or Transmission teams.")]);
        if ui.dir.join("crash.txt").exists() { o.push(link("crash", "Copy the last crash report", "To paste into a GitHub issue. It holds no addresses or passwords.")) } o
    }
    fn progress(&self, ui: &Rc<Ui>) -> f32 { if ui.fetching.get() { PERCENT.with(|p| p.load(Relaxed)) as f32 / 100. } else { -1. } }
    fn flip(self: Rc<Self>, ui: &Rc<Ui>, k: &str, on: bool) { { let mut s = ui.set.borrow_mut(); match k { "by-server" => { s.by_server = on; if let Some(w) = ui.win.upgrade() { use slint::ComponentHandle; w.global::<crate::T>().set_by_server(on) } } "auto" => s.auto_update = on, _ => { s.untested = on; ui.news.take(); } } } ui.save(); ui.show(); if k == "auto" && on { look_for_update(ui, true) } }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        match k {
            "theme" => { let on = ui.set.borrow().theme as usize; ui.choose("Theme", ["Like the system", "Day", "Night"].map(String::from).to_vec(), Some(on), |u, n| set_theme(u, n as i32)) }
            "palette" => { let on = ui.set.borrow().palette as usize; ui.choose("Colours", PALETTES.iter().map(|p| p.to_string()).collect(), Some(on), |u, n| { u.set.borrow_mut().palette = n as i32; if let Some(w) = u.win.upgrade() { use slint::ComponentHandle; w.global::<crate::T>().set_palette(n as i32) } u.save(); u.show() }) }
            "layout" => pick_layout(ui),
            "pace" => { let on = PACE.iter().position(|p| *p == ui.set.borrow().every); ui.choose("Ask for news", PACE.iter().map(|p| pace(*p)).collect(), on, |u, n| { u.set.borrow_mut().every = PACE[n]; u.save(); u.pace(); u.show() }) }
            "look" => look_for_update(ui, true), "get" => get_update(ui), "home" => platform::open_url(&format!("https://github.com/{}", update::REPO)), "crash" => { let t = std::fs::read_to_string(ui.dir.join("crash.txt")).unwrap_or_default(); ui.copy(&t) } k => { copies(ui, k); }
        }
    }
}
pub fn set_theme(u: &Rc<Ui>, n: i32) { u.set.borrow_mut().theme = n; if let Some(w) = u.win.upgrade() { use slint::ComponentHandle; w.global::<crate::T>().set_theme(n) } u.save(); u.show() }
pub fn pick_layout(ui: &Rc<Ui>) { let on = ui.set.borrow().layout as usize; ui.choose("Layout", LAYOUTS.iter().map(|p| p.0.to_string()).collect(), Some(on), |u, n| { u.set.borrow_mut().layout = n as i32; u.list.rich.set(rich(n as i32)); u.app(|a| a.set_layout(n as i32)); u.list.touch(); u.save(); u.show() }) }
fn pace(s: u64) -> String { match s { 1 => "Every second".into(), 60 => "Every minute".into(), n => format!("Every {n} seconds") } }
thread_local!(static PERCENT: Arc<AtomicU32> = Arc::new(AtomicU32::new(0)));
pub fn look_for_update(ui: &Rc<Ui>, asked: bool) {
    let u = ui.set.borrow().untested; ui.job(asked, move || update::check(VERSION, &platform::package(), u), move |ui, r| { match r { Ok(n) => { ui.set.borrow_mut().last_check = fmt::now(); match &n { Some(n) => ui.say(format!("Version {} is out{}", n.version, if asked { "" } else { ". It's under Settings." })), None if asked => ui.say("You have the newest version."), None => () } *ui.news.borrow_mut() = n } Err(e) if asked => ui.say(e), Err(_) => () } ui.save(); ui.show() })
}
fn get_update(ui: &Rc<Ui>) {
    let Some(n) = ui.news.borrow().clone() else { return }; if ui.fetching.replace(true) { return } let to = platform::scratch().join(&n.name); let p = PERCENT.with(|p| p.clone()); p.store(0, Relaxed); let t = Rc::new(slint::Timer::default()); { let t2 = Rc::downgrade(&t); t.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || { let _ = &t2; if let Some(u) = crate::ui::ui() { u.show() } }) }
    ui.job(false, move || { let _ = std::fs::create_dir_all(to.parent().unwrap()); update::fetch(&n, &to, &p).map(|_| to) }, move |u, r| { t.stop(); match r { Ok(f) => { u.say("Installing…"); platform::install(&f) } Err(e) => { u.fetching.set(false); u.say(e) } } u.show() })
}

// ---- Every API call ----
struct Calls { kind: Kind, find: RefCell<String> }
fn group_name(g: &str) -> &str { match g { "app" => "Application", "auth" => "Signing in", "clientdata" => "Data kept for apps", "log" => "Log", "sync" => "Changes", "transfer" => "Transfers", "torrents" | "torrent" => "Torrents", "torrentcreator" => "Torrent creator", "rss" => "RSS", "search" => "Search", "session" => "Session", "queue" => "Queue", "group" => "Bandwidth groups", _ => "Other" } }
impl Screen for Calls {
    fn title(&self) -> String { "API explorer".into() }
    fn sub(&self, _: &Rc<Ui>) -> String { format!("Every {} request", self.kind.name()) }
    fn rows(&self, _: &Rc<Ui>, _: usize) -> Vec<Row> {
        let f = self.find.borrow().to_lowercase(); let mut o = vec![text("find", "Find a request", &self.find.borrow(), "limit, tracker, category…"), link("!raw", "Write a request yourself", "For anything newer than this app")]; let mut g = "";
        for c in catalogue::calls(self.kind).iter().filter(|c| f.trim().is_empty() || c.name.to_lowercase().contains(f.trim()) || c.about.to_lowercase().contains(f.trim())) { if c.group() != g { g = c.group(); o.push(head(group_name(g))) } o.push(link(c.name, c.about, c.name)) } if o.len() == 2 { o.push(note("No request by that name.")) } o
    }
    fn typed(self: Rc<Self>, ui: &Rc<Ui>, _: &str, t: &str) { *self.find.borrow_mut() = t.into(); ui.show() }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) { if k == "!raw" { return raw(ui, self.kind) } if let Some(c) = catalogue::calls(self.kind).into_iter().find(|c| c.name == k) { call(ui, c) } }
}
fn call(ui: &Rc<Ui>, c: Call) {
    let q = ui.kind() == Kind::Qbittorrent; let chosen = ui.chosen(); let names: Vec<(String, String)> = ui.client().map(|c| { let s = c.store.lock().unwrap(); ui.list.ids().iter().take(2000).filter_map(|i| s.get(i).map(|t| (t.id.to_string(), t.name.to_string()))).collect() }).unwrap_or_default();
    let mut b = vec![bx("", c.name, Is::Note, "", "")];
    for p in &c.params {
        let t = if p.must { p.name.to_string() } else { format!("{} (optional)", p.name) }; let maybe = |mut v: Vec<(String, String)>| { if !p.must { v.insert(0, (String::new(), "Leave out".into())) } v };
        b.push(match p.ask {
            Ask::Text => bx(p.name, &t, Is::Text, "", ""), Ask::List => bx(p.name, &t, Is::Text, "", "With commas between"), Ask::Numbers => bx(p.name, &t, Is::Text, "", "0, 1, 2"), Ask::Lines => bx(p.name, &t, Is::Lines, "", ""), Ask::Int | Ask::Float => bx(p.name, &t, Is::Text, "", "A number"),
            Ask::Yes => bx(p.name, &t, Is::Pick(maybe(vec![("true".into(), "Yes".into()), ("false".into(), "No".into())])), if p.must { "false" } else { "" }, ""), Ask::Choice(o) => bx(p.name, &t, Is::Pick(maybe(o.split('/').map(|x| (x.to_string(), x.to_string())).collect())), if p.must { o.split('/').next().unwrap_or("") } else { "" }, ""), Ask::File => bx("!file", &format!("Choose a file for {}", p.name), Is::Button(0), "", ""),
            Ask::Torrents | Ask::One => { let mut o = names.clone(); let many = p.ask == Ask::Torrents; let mut now = if p.must { names.first().map(|x| x.0.clone()).unwrap_or_default() } else { String::new() }; if many && chosen.len() > 1 { now = chosen.join("|"); o.insert(0, (now.clone(), format!("The {} chosen torrents", chosen.len()))) } else if let Some(x) = chosen.first() { now = x.to_string() } if many { o.insert(0, if q { ("all".into(), "All torrents".into()) } else { ("recently_active".into(), "Recently active torrents".into()) }) } bx(p.name, &t, Is::Pick(maybe(o)), now, "") }
        });
    }
    if c.params.is_empty() { b.push(bx("", "Nothing to fill in.", Is::Note, "", "")) } let title = c.about.to_string(); let c = Rc::new(c);
    ui.push(Rc::new(Form { touch: Some(Box::new(|u, f, k| if k == "!file" { let f = f.clone(); u.files(false, move |u, v| { let n = v[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(); match std::fs::read(&v[0]) { Ok(d) => { u.say(format!("{n}, {}", fmt::bytes(d.len() as u64))); *f.files.borrow_mut() = vec![(n, d)] } Err(e) => u.say(e.to_string()) } }) })), ..Form::new(&title, "Send", b, move |u, f| {
        let (c2, v, file) = ((*c).clone(), f.values(), f.files.borrow().first().cloned()); let name = c.name; let go = move |u: &Rc<Ui>| u.ask(move |x| x.call(&c2, &v, file), move |u, r| { u.poke(); match r { Reply::File { name, data } => u.keep(name, data), Reply::Text(t) => answer(u, name, t) } }); if c.risky() { u.confirm("Send this request?", &format!("{name} can remove or change things on the server."), "Send", "", move |u, _| go(u)) } else { go(u) } }) }))
}
fn raw(ui: &Rc<Ui>, k: Kind) {
    let q = k == Kind::Qbittorrent; let mut b = vec![]; if q { b.push(bx("m", "Method", Is::Pick(vec![("GET".into(), "GET".into()), ("POST".into(), "POST".into())]), "GET", "")) } b.extend([bx("p", if q { "Path after /api/v2/" } else { "Method, in version 4.1 spelling" }, Is::Text, "", if q { "torrents/info" } else { "session_stats" }), bx("b", if q { "Parameters, one name=value per line" } else { "Parameters, as JSON" }, Is::Lines, "", if q { "filter=active" } else { "{}" })]);
    ui.push(Rc::new(Form::new("Your own request", "Send", b, |u, f| { let (m, p, b) = (f.get("m"), f.get("p").trim().to_string(), f.get("b")); if p.is_empty() { return u.say("Type where to send it first.") } let n = p.clone(); u.ask(move |c| c.raw(&m, &p, &b), move |u, r| { u.poke(); if let Reply::Text(t) = r { answer(u, &n, t) } }) })))
}
struct Answer { name: String, text: String }
fn answer(ui: &Rc<Ui>, name: &str, text: String) { ui.push(Rc::new(Answer { name: name.into(), text })) }
impl Screen for Answer {
    fn title(&self) -> String { "Answer".into() }
    fn sub(&self, _: &Rc<Ui>) -> String { self.name.clone() }
    fn extra(&self) -> &'static str { "copy" }
    fn button(&self) -> String { "Save as a file".into() }
    fn press(self: Rc<Self>, ui: &Rc<Ui>) { ui.keep(format!("{}.{}", self.name.replace(['/', '\\'], "-"), if self.text.starts_with(['{', '[']) { "json" } else { "txt" }), self.text.clone().into_bytes()) }
    fn press_extra(self: Rc<Self>, ui: &Rc<Ui>) { ui.copy(&self.text) }
    fn rows(&self, _: &Rc<Ui>, _: usize) -> Vec<Row> { let n = self.text.lines().count(); let mut o: Vec<Row> = self.text.lines().take(3000).map(|l| code(l.chars().take(2000).collect::<String>())).collect(); if n > 3000 { o.push(note(format!("{} more lines. Copy or save to see them all.", n - 3000))) } o }
}
