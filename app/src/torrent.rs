//! One torrent up close, and what can be done to one or several.
use crate::{Row, list, platform, ui::*};
use rustyremote_core::{Act, File, Kind, Peer, State, Text, Torrent, Tracker, Want, client::Api, fmt};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::{cell::{Cell, RefCell}, rc::Rc};

#[derive(Default)]
struct Seen { info: Option<Vec<(String, String)>>, pieces: Vec<u8>, files: Option<Vec<File>>, trackers: Option<Vec<Tracker>>, seeds: Vec<String>, peers: Option<Vec<Peer>> }
pub struct Detail { id: Text, seen: RefCell<Seen>, turn: Cell<u32> }
/// Pieces as a strip: grey is missing, bright is here, amber is on its way.
fn strip(p: &[u8]) -> Image {
    let w = p.len().clamp(1, 600); let mut b = SharedPixelBuffer::<Rgba8Pixel>::new(w as u32, 1);
    for (x, o) in b.make_mut_slice().iter_mut().enumerate() { let (a, z) = (x * p.len() / w, ((x + 1) * p.len() / w).max(x * p.len() / w + 1).min(p.len())); let s = p.get(a..z).unwrap_or(&[]); let n = s.len().max(1); let (have, get) = (s.iter().filter(|x| **x == 2).count(), s.iter().any(|x| *x == 1)); *o = if get { Rgba8Pixel::new(0xe0, 0xa0, 0x30, 255) } else { Rgba8Pixel::new(0x1f, 0x9a, 0xc4, (have * 255 / n) as u8) } }
    Image::from_rgba8(b)
}
const WANTS: [Want; 5] = [Want::Skip, Want::Low, Want::Normal, Want::High, Want::Max];
fn wants(k: Kind) -> Vec<Want> { WANTS.into_iter().filter(|w| *w != if k == Kind::Qbittorrent { Want::Low } else { Want::Max }).collect() }
impl Detail {
    pub fn new(id: Text) -> Rc<Self> { Rc::new(Detail { id, seen: Default::default(), turn: Cell::new(0) }) }
    fn now(&self, ui: &Ui) -> Option<Torrent> { ui.client().and_then(|c| c.store.lock().unwrap().get(&self.id).cloned()) }
    fn one(&self) -> Vec<Text> { vec![self.id.clone()] }
    fn fetch(self: &Rc<Self>, ui: &Rc<Ui>, tab: usize) {
        let (id, me) = (self.id.clone(), self.clone()); let pieces = self.turn.get() % 5 == 0; self.turn.set(self.turn.get() + 1);
        match tab {
            0 => {
                // The pieces are a long answer, so they come separately and don't hold up the rest.
                if pieces { let (id, me) = (id.clone(), me.clone()); ui.peek(move |c| Ok(c.pieces(&id).unwrap_or_default()), move |u, p| { me.seen.borrow_mut().pieces = p; if u.is_top(&me) { u.show() } }) }
                ui.peek(move |c| c.info(&id), move |u, i| { me.seen.borrow_mut().info = Some(i); if u.is_top(&me) { u.show() } })
            }
            1 => ui.peek(move |c| c.files(&id), move |u, mut f| { f.sort_by(|a, b| (a.name.rsplit_once('/').map(|x| x.0), &a.name).cmp(&(b.name.rsplit_once('/').map(|x| x.0), &b.name))); me.seen.borrow_mut().files = Some(f); if u.is_top(&me) { u.show() } }),
            2 => ui.peek(move |c| Ok((c.trackers(&id)?, c.seeds(&id).unwrap_or_default())), move |u, (t, s)| { { let mut x = me.seen.borrow_mut(); x.trackers = Some(t); x.seeds = s } if u.is_top(&me) { u.show() } }),
            _ => ui.peek(move |c| c.peers(&id), move |u, mut p| { p.sort_by(|a, b| (b.dl + b.ul).cmp(&(a.dl + a.ul)).then(a.address.cmp(&b.address))); me.seen.borrow_mut().peers = Some(p); if u.is_top(&me) { u.show() } }),
        }
    }
    fn after(self: &Rc<Self>, ui: &Rc<Ui>, a: Act, said: &'static str) { let (ids, me) = (self.one(), self.clone()); ui.ask(move |c| c.act(&ids, &a), move |u, _| { u.say(said); u.poke(); let t = u.tab(); me.fetch(u, t) }) }
}
impl Screen for Detail {
    fn title(&self) -> String { ui().and_then(|u| self.now(&u)).map(|t| t.name.to_string()).unwrap_or_default() }
    fn sub(&self, ui: &Rc<Ui>) -> String { self.now(ui).map(|t| { let i = list::item(&t, false); let mut o = vec![format!("{} {}", i.status, i.done)]; if t.dl > 0 { o.push(format!("↓ {}", i.down)) } if t.ul > 0 { o.push(format!("↑ {}", i.up)) } if !i.eta.is_empty() { o.push(format!("{} left", i.eta)) } o.join("  ·  ") }).unwrap_or_default() }
    fn tabs(&self) -> Vec<&'static str> { vec!["Details", "Files", "Trackers", "Peers"] }
    fn extra(&self) -> &'static str { "more" }
    fn place(&self) -> i32 { 0 }
    fn torrent(&self) -> Option<Text> { Some(self.id.clone()) }
    fn progress(&self, ui: &Rc<Ui>) -> f32 { self.now(ui).map_or(0., |t| t.progress) }
    fn alive(&self, ui: &Rc<Ui>) -> bool { self.now(ui).is_some() }
    fn load(self: Rc<Self>, ui: &Rc<Ui>, tab: usize) { self.turn.set(0); self.fetch(ui, tab) }
    fn tick(self: Rc<Self>, ui: &Rc<Ui>, tab: usize) { self.fetch(ui, tab) }
    fn press_extra(self: Rc<Self>, ui: &Rc<Ui>) { actions(ui, self.one()) }
    fn rows(&self, ui: &Rc<Ui>, tab: usize) -> Vec<Row> {
        let Some(t) = self.now(ui) else { return vec![] }; let s = self.seen.borrow(); let q = ui.kind() == Kind::Qbittorrent; let wait = || vec![note("Loading…")];
        match tab {
            0 => {
                let mut o = vec![]; if !s.pieces.is_empty() { o.push(picture(strip(&s.pieces))) } if !t.error.is_empty() { o.push(Row { tone: 4, ..note(&*t.error) }) }
                o.push(if t.stopped() || t.state == State::Error { button("start", "Start", 1) } else { button("stop", "Stop", 0) });
                if t.size > 0 { o.push(fact("Done", format!("{} of {}", fmt::bytes(t.size - t.left.min(t.size)), fmt::bytes(t.size)))) } if !t.category.is_empty() { o.push(fact("Category", &*t.category)) } if !t.tags.is_empty() { o.push(fact(if q { "Tags" } else { "Labels" }, &*t.tags)) }
                match &s.info { Some(i) => o.extend(i.iter().map(|(k, v)| fact(k, &**v))), None => o.extend(wait()) } o
            }
            1 => {
                let Some(f) = &s.files else { return wait() }; if f.is_empty() { return vec![note("The files aren't known yet. They come with the torrent's details.")] }
                let mut o = vec![]; if f.len() > 1 { o.push(link("all", format!("{} files", f.len()), "Set the priority of all of them")) } let mut dir = None; let top = format!("{}/", t.name);
                for x in f {
                    let (d, n) = x.name.rsplit_once('/').unwrap_or(("", &x.name)); if dir != Some(d) { dir = Some(d); let short = format!("{d}/"); let short = short.strip_prefix(&top).unwrap_or(&short).trim_end_matches('/'); if !short.is_empty() { o.push(head(short)) } }
                    o.push(Row { progress: x.progress, on: x.want != Want::Skip, menu: true, tone: 0, ..item(&x.index.to_string(), n, format!("{}  ·  {}", fmt::bytes(x.size), x.want.label()), fmt::percent(x.progress)) });
                } o
            }
            2 => {
                let Some(l) = &s.trackers else { return wait() }; let mut o = vec![];
                for (n, x) in l.iter().enumerate() {
                    let mut d = vec![x.status.clone()]; if x.seeds >= 0 { d.push(format!("{} seeds", x.seeds)) } if x.leeches >= 0 { d.push(format!("{} leeches", x.leeches)) } if x.peers > 0 { d.push(format!("{} peers", x.peers)) } if x.next > 0 { d.push(format!("again in {}", fmt::span(x.next))) } let mut d = d.join("  ·  "); if !x.message.is_empty() { d += "\n"; d += &x.message }
                    o.push(Row { menu: !x.fixed, tone: if x.ok || x.fixed || x.message.is_empty() { 0 } else { 4 }, ..item(&format!("t{n}"), &*x.url, d, if x.fixed || x.tier < 0 { String::new() } else { format!("Tier {}", x.tier) }) });
                }
                o.push(button("add-tracker", "Add trackers", 0)); if !s.seeds.is_empty() || q { o.push(head("Web seeds")) } for (n, x) in s.seeds.iter().enumerate() { o.push(Row { menu: q, ..item(&format!("s{n}"), &**x, "", "") }) } if q { o.push(button("add-seed", "Add a web seed", 0)) } o
            }
            _ => {
                let Some(p) = &s.peers else { return wait() }; let mut o = vec![]; if p.is_empty() { o.push(note("Not connected to anyone right now.")) }
                for x in p { let mut d = vec![]; for t in [&x.client, &x.country, &x.flags] { if !t.is_empty() { d.push(t.clone()) } } if x.downloaded + x.uploaded > 0 { d.push(format!("↓ {} ↑ {}", fmt::bytes(x.downloaded), fmt::bytes(x.uploaded))) } let mut v = vec![]; if x.dl > 0 { v.push(format!("↓ {}", fmt::speed(x.dl))) } if x.ul > 0 { v.push(format!("↑ {}", fmt::speed(x.ul))) } o.push(Row { progress: x.progress, on: true, menu: true, ..item(&format!("p{}", x.address), &*x.address, d.join("  ·  "), v.join("  ")) }) }
                if q { o.push(button("add-peer", "Add peers", 0)) } o
            }
        }
    }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        if copies(ui, k) { return }
        match k {
            "start" => ui.deed(self.one(), Act::Start, ""), "stop" => ui.deed(self.one(), Act::Stop, ""),
            "add-tracker" => { let me = self.clone(); ui.push(Rc::new(Form::new("Add trackers", "Add", vec![bx("v", "Addresses, one per line", Is::Lines, "", "udp://tracker.example:80/announce")], move |u, f| { let v = f.get("v"); u.pop(); if !v.trim().is_empty() { me.after(u, Act::AddTrackers(v), "Trackers added") } }))) }
            "add-seed" => { let me = self.clone(); prompt(ui, "Add a web seed", "Address", "", "Add", move |u, v| if !v.is_empty() { me.after(u, Act::AddSeed(v), "Web seed added") }) }
            "add-peer" => { let me = self.clone(); prompt(ui, "Add peers", "host:port, several with spaces between", "", "Add", move |u, v| if !v.is_empty() { me.after(u, Act::AddPeers(v), "Peers added") }) }
            "all" => { let all: Vec<usize> = self.seen.borrow().files.iter().flatten().map(|f| f.index).collect(); self.want(ui, all, None) }
            k => if let Ok(n) = k.parse::<usize>() { let now = self.seen.borrow().files.iter().flatten().find(|f| f.index == n).map(|f| f.want); self.want(ui, vec![n], now) } else { self.menu(ui, k) }
        }
    }
    fn menu(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        let q = ui.kind() == Kind::Qbittorrent;
        if let Ok(n) = k.parse::<usize>() {
            let Some(name) = self.seen.borrow().files.iter().flatten().find(|f| f.index == n).map(|f| f.name.clone()) else { return }; let dir = name.rsplit_once('/').map(|x| x.0.to_string()); let short = name.rsplit('/').next().unwrap_or("").to_string();
            let mut o = vec!["Change priority".to_string(), "Rename".into(), "Copy name".into()]; if dir.is_some() { o.push("Rename its folder".into()) } let dl = q && matches!(ui.client().as_deref().map(|c| &c.api), Some(Api::Q(x)) if x.api() >= 21200); if dl { o.push("Download to this device".into()) } let last = o.len() - 1;
            return ui.choose(&short.clone(), o, None, move |u, x| match x {
                0 => self.tap(u, &n.to_string()), 2 => u.copy(&short), x if dl && x == last => { let id = self.id.clone(); let n2 = short.clone(); u.ask(move |c| c.q()?.ask("GET", "torrents/downloadFile", &[("hash", &id), ("file", &n.to_string())], &[]).or_else(|_| c.q()?.ask("GET", "torrents/downloadFile", &[("hash", &id), ("file", &name)], &[])), move |u, a| u.keep(n2, a.body)) }
                x => { let folder = x == 3; let (from, old) = if folder { let d = dir.clone().unwrap(); let s = d.rsplit('/').next().unwrap_or("").to_string(); (d, s) } else { (name, short) }; let base = from.rsplit_once('/').map(|x| format!("{}/", x.0)).unwrap_or_default(); prompt(u, "Rename", "New name", &old, "Rename", move |u, v| if !v.is_empty() && !v.contains('/') { self.after(u, Act::RenamePath { from: from.clone(), to: format!("{base}{v}"), folder }, "Renamed") }) }
            });
        }
        let (kind, n) = k.split_at(1);
        match kind {
            "t" => { let Some(url) = n.parse::<usize>().ok().and_then(|n| self.seen.borrow().trackers.iter().flatten().nth(n).filter(|t| !t.fixed).map(|t| t.url.clone())) else { return }; ui.choose(&url.clone(), ["Copy address", "Change", "Announce now", "Remove"].map(String::from).to_vec(), None, move |u, x| match x { 0 => u.copy(&url), 1 => { let from = url.clone(); prompt(u, "Change tracker", "Address", &url, "Save", move |u, v| if !v.is_empty() && v != from { self.after(u, Act::EditTracker { from: from.clone(), to: v }, "Tracker changed") }) } 2 => self.after(u, Act::Announce, "Announcing"), _ => self.after(u, Act::RemoveTracker(url), "Tracker removed") }) }
            "s" => { let Some(url) = n.parse::<usize>().ok().and_then(|n| self.seen.borrow().seeds.get(n).cloned()) else { return }; let o = if q { vec!["Copy address".into(), "Remove".into()] } else { vec!["Copy address".to_string()] }; ui.choose(&url.clone(), o, None, move |u, x| if x == 0 { u.copy(&url) } else { self.after(u, Act::RemoveSeed(url), "Web seed removed") }) }
            "p" => { let a = n.to_string(); let mut o = vec!["Copy address".to_string()]; if q { o.push("Ban for good".into()) } ui.choose(&a.clone(), o, None, move |u, x| if x == 0 { u.copy(&a) } else { u.ask(move |c| c.q()?.post("transfer/banPeers", &[("peers", &a)]), |u, _| u.say("Banned")) }) }
            _ => (),
        }
    }
}
impl Detail { fn want(self: Rc<Self>, ui: &Rc<Ui>, files: Vec<usize>, now: Option<Want>) { let w = wants(ui.kind()); let on = now.and_then(|n| w.iter().position(|x| *x == n)); ui.choose("Priority", w.iter().map(|x| x.label().to_string()).collect(), on, move |u, n| self.after(u, Act::FilePriority { files, to: w[n] }, "Priority set")) } }

pub fn remove(ui: &Rc<Ui>, ids: Vec<Text>) {
    if ids.is_empty() { return } let Some(c) = ui.client() else { return }; let name = c.store.lock().unwrap().get(&ids[0]).map(|t| t.name.to_string()).unwrap_or_default();
    let t = if ids.len() == 1 { "Remove this torrent?".to_string() } else { format!("Remove {} torrents?", ids.len()) }; ui.confirm(&t, if ids.len() == 1 { &name } else { "" }, "Remove", "Also delete the files", move |u, files| { u.clear(); u.deed(ids, Act::Delete { files }, "Removed") })
}

/// Everything one or more torrents can be told to do.
struct Actions { ids: Vec<Text> }
pub fn actions(ui: &Rc<Ui>, ids: Vec<Text>) { if platform::MOUSE { return menu(ui, ids) } if !ids.is_empty() { ui.push(Rc::new(Actions { ids })) } }
impl Actions { fn all(&self, ui: &Ui) -> Vec<Torrent> { ui.client().map(|c| { let s = c.store.lock().unwrap(); self.ids.iter().filter_map(|i| s.get(i).cloned()).collect() }).unwrap_or_default() } }
/// Does one of the things `Actions` offers.
pub fn run(ui: &Rc<Ui>, ids: Vec<Text>, k: &str) { Rc::new(Actions { ids }).tap(ui, k) }
/// The same things as a menu at the pointer.
pub fn menu(ui: &Rc<Ui>, ids: Vec<Text>) {
    use crate::menu::{pic, *}; let a = Rc::new(Actions { ids: ids.clone() }); let v = a.all(ui); let Some(c) = ui.client() else { return }; if v.is_empty() { return }
    let q = c.kind() == Kind::Qbittorrent; let one = v.len() == 1; let api = match &c.api { Api::Q(x) => x.api(), Api::T(x) => x.rpc() }; let every = |f: fn(&Torrent) -> bool| v.iter().all(f); let first = &v[0]; let limit = |f: fn(&Torrent) -> i64| if v.iter().all(|t| f(t) == f(first)) { fmt::limit(f(first)) } else { String::new() };
    let (cats, tags, queueing) = { let s = c.store.lock().unwrap(); (s.categories.keys().cloned().collect::<Vec<_>>(), s.tags.clone(), s.totals.queueing) };
    let mut o = vec![it("start", pic::PLAY, "Start").able(!every(|t| !t.stopped())), it("stop", pic::STOP, "Stop").able(!every(|t| t.stopped()))];
    o.push(if q { it("force", pic::BOLT, "Force start").tick(every(|t| t.forced)) } else { it("now", pic::BOLT, "Start now, ahead of the queue") }); o.push(it("remove", pic::BIN, "Remove…").red().value("Delete")); o.push(line());
    if one { o.push(it("info", pic::INFO, "Show details").value("Enter")) }
    let mut m = vec![it("move", pic::FOLDER, "Move to another folder…")]; if one { m.push(it("rename", pic::PENCIL, "Rename…").value("F2")) } if q && api >= 21500 { m.push(it("comment", pic::LOG, "Comment…")) } m.extend([it("check", pic::TICK, "Check the data again"), it("announce", pic::HORN, "Announce to trackers"), line()]);
    if q { m.extend([it("super", 0, "Super seeding").tick(every(|t| t.super_seed)), it("seq", 0, "Download in order").tick(every(|t| t.sequential)), it("fl", 0, "First and last pieces first").tick(every(|t| t.first_last)), it("auto", 0, "Automatic management").tick(every(|t| t.auto))]) }
    else { if api >= 18 { m.push(it("seq", pic::DOWN, "Download in order…")) } m.push(it("peers", pic::SERVER, "Most peers…")); if api >= 17 { m.push(it("group", pic::SLOW, "Bandwidth group…")) } m.push(it("honour", pic::SLOW, "Follow the global limits…")) }
    o.push(it("", pic::TOOLS, "Advanced").with(m));
    if !q { let p = |n: i8| v.iter().all(|t| t.priority.signum() == n); o.push(it("", pic::UP, "Priority").with(vec![it("pri:1", 0, "High").now(p(1)), it("pri:0", 0, "Normal").now(p(0)), it("pri:-1", 0, "Low").now(p(-1))])) }
    o.push(it("", pic::QUEUE, "Queue").able(queueing || !q).value(if queueing || !q { "" } else { "Off on the server" }).with(vec![it("top", pic::UP, "To the top"), it("up", 0, "Up"), it("down", 0, "Down"), it("bottom", pic::DOWN, "To the bottom")]));
    if q { let mut m = vec![it("newcat", pic::ADD, "New category…"), it("cat:", 0, "No category").now(every(|t| t.category.is_empty()))]; if !cats.is_empty() { m.push(line()) } m.extend(cats.iter().map(|c| it(&format!("cat:{c}"), 0, &**c).now(v.iter().all(|t| *t.category == **c)))); o.push(it("", pic::LABEL, "Category").with(m)) }
    if q || api >= 16 { let mut m = vec![it("newtag", pic::ADD, if q { "New tag…" } else { "New label…" }), it("notags", pic::CLOSE, if q { "Take all tags off" } else { "Take all labels off" }).able(!every(|t| t.tags.is_empty()))]; if !tags.is_empty() { m.push(line()) } m.extend(tags.iter().map(|x| it(&format!("tag:{x}"), 0, &**x).tick(v.iter().all(|t| t.has_tag(x))))); o.push(it("", pic::TAG, if q { "Tags" } else { "Labels" }).with(m)) }
    o.push(it("", pic::SLOW, "Speed and seeding").with(vec![it("dl", pic::DOWN, "Download limit…").value(limit(|t| t.dl_limit)), it("ul", pic::UP, "Upload limit…").value(limit(|t| t.ul_limit)), it("share", pic::STOP, "When to stop seeding…")]));
    let mut m = vec![it("names", 0, if one { "Name" } else { "Names" }), it("hash", 0, if one { "Hash" } else { "Hashes" })]; if one { m.push(it("magnet", pic::MAGNET, "Magnet link")) } o.push(it("", pic::COPY, "Copy").with(m));
    if q && one && api >= 20811 { o.push(it("export", pic::SAVE, "Save the .torrent file")) } o.extend([line(), it("every", pic::BOX_ON, "Choose all").value("Ctrl+A")]);
    let ticked = |k: &str| match k { "force" => every(|t| t.forced), "super" => every(|t| t.super_seed), "seq" => every(|t| t.sequential), "fl" => every(|t| t.first_last), "auto" => every(|t| t.auto), k => k.strip_prefix("tag:").is_some_and(|x| v.iter().all(|t| t.has_tag(x))) };
    let ticks: Vec<String> = o.iter().chain(o.iter().flat_map(|e| &e.kids)).filter(|e| ticked(&e.key)).map(|e| e.key.clone()).collect();
    ui.popup(o, move |u, k| {
        let on = !ticks.iter().any(|x| x == k); if let Some(x) = k.strip_prefix("cat:") { return u.deed(ids, Act::Category(x.into()), if x.is_empty() { "Category taken off" } else { "Category set" }) } if let Some(x) = k.strip_prefix("tag:") { return u.deed(ids, Act::Tag(x.into(), on), if on { "Added" } else { "Taken off" }) } if let Some(n) = k.strip_prefix("pri:") { return u.deed(ids, Act::Priority(n.parse().unwrap_or(0)), "Priority set") }
        match k { "info" => u.open_torrent(&ids[0]), "every" => u.act("every"), "notags" => u.deed(ids, Act::Tags(vec![]), "Taken off"), "force" | "super" | "fl" | "auto" => a.flip(u, k, on), "seq" if q => a.flip(u, k, on),
            "newcat" => prompt(u, "New category", "Name", "", "Use it", move |u, v| if !v.is_empty() { u.deed(ids.clone(), Act::Category(v), "Category set") }), "newtag" => prompt(u, if q { "New tag" } else { "New label" }, "Name", "", "Add", move |u, v| { let v = split(&v).join(","); if !v.is_empty() { u.deed(ids.clone(), Act::Tag(v, true), "Added") } }), k => a.tap(u, k) }
    })
}
/// A right click beside the torrents.
pub fn nowhere(ui: &Rc<Ui>) {
    use crate::menu::{pic, *}; let on = ui.app(|a| a.get_ready()); let any = !ui.list.ids().is_empty(); let now = ui.set.borrow().sort; let all = ui.list.ids();
    ui.popup(vec![it("add", pic::ADD, "Add torrent…").value("Ctrl+N").able(on), line(), it("every", pic::BOX_ON, "Choose all").value("Ctrl+A").able(any), it("start", pic::PLAY, "Start everything in this list").able(any), it("stop", pic::STOP, "Stop everything in this list").able(any), line(), it("", pic::SORT, "Sort by").with(list::SORTS.iter().enumerate().map(|(i, s)| it(&format!("sort:{i}"), 0, *s).now(i as i32 == now)).collect()), it("layout", pic::LIST, "Layout…"), it("refresh", pic::REFRESH, "Refresh").value("F5")],
        move |u, k| match k { "start" => u.deed(all, Act::Start, "Started"), "stop" => u.deed(all, Act::Stop, "Stopped"), k => if let Some(n) = k.strip_prefix("sort:") { u.app(|a| a.invoke_order(n.parse().unwrap_or(0))) } else { u.act(k) } })
}
impl Screen for Actions {
    fn title(&self) -> String { if self.ids.len() == 1 { "Actions".into() } else { format!("{} torrents", self.ids.len()) } }
    fn sub(&self, ui: &Rc<Ui>) -> String { if self.ids.len() == 1 { self.all(ui).first().map(|t| t.name.to_string()).unwrap_or_default() } else { String::new() } }
    fn alive(&self, ui: &Rc<Ui>) -> bool { !self.all(ui).is_empty() }
    fn rows(&self, ui: &Rc<Ui>, _: usize) -> Vec<Row> {
        let v = self.all(ui); let Some(c) = ui.client() else { return vec![] }; let q = c.kind() == Kind::Qbittorrent; let one = v.len() == 1; let api = match &c.api { Api::Q(x) => x.api(), Api::T(x) => x.rpc() };
        let every = |f: fn(&Torrent) -> bool| v.iter().all(f); let same = |f: fn(&Torrent) -> Text| { let a = v.first().map(f).unwrap_or("".into()); if v.iter().all(|t| f(t) == a) { a.to_string() } else { "Different ones".into() } }; let limit = |f: fn(&Torrent) -> i64| { let a = v.first().map(f).unwrap_or(0); if v.iter().all(|t| f(t) == a) { fmt::limit(a) } else { "Different ones".into() } };
        // Arrows only on what opens something first.
        let now = ["start", "stop", "now", "check", "announce", "top", "up", "down", "bottom", "magnet", "hash", "names", "export", "share-out"]; let l = |k: &str, t: &str, v: &str| Row { value: v.into(), on: !now.contains(&k), ..link(k, t, "") };
        let mut o = vec![head("Run")]; if !every(|t| !t.stopped()) { o.push(l("start", "Start", "")) } if !every(|t| t.stopped()) { o.push(l("stop", "Stop", "")) }
        if q { o.push(flip("force", "Force start", "Ignores the queue and share limits", every(|t| t.forced))) } else { o.push(l("now", "Start now, ahead of the queue", "")) }
        o.extend([l("check", "Check the data again", ""), l("announce", "Announce to trackers", ""), head("Queue"), l("top", "To the top", ""), l("up", "Up", ""), l("down", "Down", ""), l("bottom", "To the bottom", ""), head("Organise")]);
        if q { o.push(l("category", "Category", &same(|t| t.category.clone()))) } if q || api >= 16 { o.push(l("tags", if q { "Tags" } else { "Labels" }, &same(|t| t.tags.clone()))) } o.push(l("move", "Move to another folder", "")); if one { o.push(l("rename", "Rename", "")) } if q && api >= 21500 { o.push(l("comment", "Comment", "")) }
        o.extend([head("Speed and seeding"), l("dl", "Download limit", &limit(|t| t.dl_limit)), l("ul", "Upload limit", &limit(|t| t.ul_limit)), l("share", "When to stop seeding", "")]);
        if q { o.extend([flip("super", "Super seeding", "", every(|t| t.super_seed)), flip("seq", "Download in order", "", every(|t| t.sequential)), flip("fl", "First and last pieces first", "So media files can be previewed", every(|t| t.first_last)), flip("auto", "Automatic management", "The category decides the folder", every(|t| t.auto))]) }
        else { let p = v.first().map_or(0, |t| t.priority); o.push(l("priority", "Priority", if every(|t| t.priority == 0) { "Normal" } else if v.iter().any(|t| t.priority != p) { "Different ones" } else if p > 0 { "High" } else { "Low" })); if api >= 18 { o.push(l("seq", "Download in order", "")) } if api >= 17 { o.push(l("group", "Bandwidth group", "")) } o.extend([l("peers", "Most peers", ""), l("honour", "Follow the global speed limits", "")]) }
        o.push(head("Share")); if one { o.push(l("magnet", "Copy magnet link", "")) } o.extend([l("hash", if one { "Copy hash" } else { "Copy hashes" }, ""), l("names", if one { "Copy name" } else { "Copy names" }, "")]); if q && one && api >= 20811 { o.push(l("export", "Save the .torrent file", "")) } if one { o.push(l("share-out", "Send magnet link to an app", "")) }
        o.push(button("remove", "Remove", 2)); o
    }
    fn flip(self: Rc<Self>, ui: &Rc<Ui>, k: &str, on: bool) { let a = match k { "force" => Act::ForceStart(on), "super" => Act::SuperSeed(on), "seq" => Act::Sequential(on), "fl" => Act::FirstLast(on), _ => Act::Auto(on) }; ui.deed(self.ids.clone(), a, if on { "Turned on" } else { "Turned off" }) }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        let ids = self.ids.clone(); let v = self.all(ui); let first = v.first().cloned().unwrap_or_default(); let q = ui.kind() == Kind::Qbittorrent; let yes_no = |t: &str, f: fn(bool) -> Act| { let ids = ids.clone(); ui.choose(t, vec!["Yes".into(), "No".into()], None, move |u, n| u.deed(ids, f(n == 0), "Done")) };
        let speed = |t: &'static str, now: i64, f: fn(i64) -> Act| { let ids = ids.clone(); ui.push(Rc::new(Form::new(t, "Save", vec![bx("v", "KiB/s, 0 for no limit", Is::Number, (now / 1024).to_string(), "0")], move |u, x| match x.num("v") { Ok(n) => { u.pop(); u.deed(ids.clone(), f(n * 1024), "Limit set") } Err(e) => u.say(e) }))) };
        match k {
            "start" => ui.deed(ids, Act::Start, "Started"), "stop" => ui.deed(ids, Act::Stop, "Stopped"), "now" => ui.deed(ids, Act::ForceStart(true), "Started"), "check" => ui.deed(ids, Act::Recheck, "Checking"), "announce" => ui.deed(ids, Act::Announce, "Announcing"),
            "top" => ui.deed(ids, Act::QueueTop, "Moved"), "up" => ui.deed(ids, Act::QueueUp, "Moved"), "down" => ui.deed(ids, Act::QueueDown, "Moved"), "bottom" => ui.deed(ids, Act::QueueBottom, "Moved"),
            "category" => crate::server::pick_category(ui, &first.category, move |u, c| u.deed(ids.clone(), Act::Category(c), "Category set")),
            "tags" => { let known = ui.client().map(|c| c.store.lock().unwrap().tags.join(", ")).unwrap_or_default(); let mut b = vec![bx("v", "With commas between; empty for none", Is::Text, &*first.tags, "")]; if !known.is_empty() { b.push(bx("", &format!("In use: {known}"), Is::Note, "", "")) } ui.push(Rc::new(Form::new(if q { "Tags" } else { "Labels" }, "Save", b, move |u, f| { let t = split(&f.get("v")); u.pop(); u.deed(ids.clone(), Act::Tags(t), "Saved") }))) }
            "move" => { let b = vec![bx("p", "Folder on the server", Is::Text, &*first.path, ""), if q { bx("", "The files move along.", Is::Note, "", "") } else { bx("m", "Move the files too", Is::Yes, "true", "Turn off if they're already there") }]; ui.push(Rc::new(Form::new("Move", "Move", b, move |u, f| { let path = f.get("p").trim().to_string(); if path.is_empty() { return u.say("Type a folder first.") } let relocate = q || f.yes("m"); u.pop(); u.deed(ids.clone(), Act::Location { path, relocate }, "Moving") }))) }
            "rename" => { let mut b = vec![bx("v", "Name", Is::Text, &*first.name, "")]; if !q { b.push(bx("", "Transmission renames the files on the disk too.", Is::Note, "", "")) } ui.push(Rc::new(Form::new("Rename", "Rename", b, move |u, f| { let v = f.get("v").trim().to_string(); if v.is_empty() { return u.say("Type a name first.") } u.pop(); u.deed(ids.clone(), Act::Rename(v), "Renamed") }))) }
            "comment" => ui.push(Rc::new(Form::new("Comment", "Save", vec![bx("v", "Comment", Is::Lines, "", "")], move |u, f| { let v = f.get("v"); u.pop(); u.deed(ids.clone(), Act::Comment(v), "Saved") }))),
            "dl" => speed("Download limit", first.dl_limit, Act::DownLimit), "ul" => speed("Upload limit", first.ul_limit, Act::UpLimit), "share" => share(ui, ids),
            "priority" => ui.choose("Priority", ["High", "Normal", "Low"].map(String::from).to_vec(), None, move |u, n| u.deed(ids, Act::Priority(1 - n as i32), "Priority set")), "seq" => yes_no("Download in order", Act::Sequential), "honour" => yes_no("Follow the global speed limits", Act::HonourLimits),
            "peers" => ui.push(Rc::new(Form::new("Most peers", "Save", vec![bx("v", "Peers", Is::Number, "", "50")], move |u, f| match f.num("v") { Ok(n) if n > 0 => { u.pop(); u.deed(ids.clone(), Act::PeerLimit(n), "Saved") } _ => u.say("Type a number above zero.") }))),
            "group" => ui.ask(|c| c.t()?.ask("group_get", serde_json::json!({})), move |u, v| { let mut n: Vec<String> = v["group"].as_array().into_iter().flatten().filter_map(|g| g["name"].as_str()).map(String::from).collect(); n.insert(0, "No group".into()); u.choose("Bandwidth group", n.clone(), None, move |u, i| u.deed(ids, Act::Group(if i == 0 { String::new() } else { n[i].clone() }), "Group set")) }),
            "magnet" | "share-out" => { let out = k == "share-out"; ui.ask(move |c| c.magnet(&ids[0]), move |u, m| if out { platform::share(&m) } else { u.copy(&m) }) } "hash" => ui.copy(&ids.join("\n")), "names" => ui.copy(&v.iter().map(|t| &*t.name).collect::<Vec<_>>().join("\n")),
            "export" => { let name = format!("{}.torrent", first.name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-")); ui.ask(move |c| c.q()?.ask("GET", "torrents/export", &[("hash", &ids[0])], &[]), move |u, a| u.keep(name, a.body)) }
            "remove" => remove(ui, ids), _ => (),
        }
    }
}
pub fn split(t: &str) -> Vec<String> { t.split([',', '\n']).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect() }
fn share(ui: &Rc<Ui>, ids: Vec<Text>) {
    let q = ui.kind() == Kind::Qbittorrent; let m = || Is::Pick(vec![("server".into(), "As the server is set".into()), ("none".into(), "Never".into()), ("own".into(), "At this value".into())]);
    let mut b = vec![bx("rm", "At a share ratio", m(), "server", ""), bx("r", "Ratio", Is::Text, "1.0", "1.0")]; if q { b.extend([bx("tm", "After seeding for", m(), "server", ""), bx("t", "Minutes", Is::Number, "1440", "")]) } b.extend([bx("im", "After being idle for", m(), "server", ""), bx("i", "Minutes idle", Is::Number, "60", "")]);
    if q { b.push(bx("after", "Then", Is::Pick([("Default", "As the server is set"), ("Stop", "Stop"), ("Remove", "Remove it"), ("RemoveWithContent", "Remove it and its files"), ("EnableSuperSeeding", "Turn on super seeding")].map(|(a, b)| (a.to_string(), b.to_string())).to_vec()), "Default", "")) }
    ui.push(Rc::new(Form::new("When to stop seeding", "Save", b, move |u, f| {
        let get = |m: &str, v: &str| -> Result<Option<f64>, String> { match f.get(m).as_str() { "none" => Ok(Some(-1.)), "own" => f.get(v).trim().replace(',', ".").parse::<f64>().ok().filter(|x| *x >= 0.).map(Some).ok_or("Type a number for every value of your own.".into()), _ => Ok(None) } };
        match (get("rm", "r"), get("tm", "t"), get("im", "i")) { (Ok(ratio), Ok(t), Ok(i)) => { u.pop(); u.deed(ids.clone(), Act::Share { ratio, time: t.map(|x| x as i64), idle: i.map(|x| x as i64), after: f.get("after") }, "Saved") } (Err(e), ..) | (_, Err(e), _) | (.., Err(e)) => u.say(e) }
    })))
}
