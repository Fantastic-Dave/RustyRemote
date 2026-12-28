//! The list of torrents. Rows are made only when they're on the screen, straight from what the server sent.
use crate::{Chip, Item, Side};
use rustyremote_core::{Client, State, Text, Torrent, fmt};
use slint::{Model, ModelNotify, ModelTracker};
use std::{cell::RefCell, cmp::Ordering, collections::{BTreeMap, HashSet}, sync::Arc};

pub const SORTS: [&str; 10] = ["Date added", "Name", "Status", "Done", "Size", "Download speed", "Upload speed", "Time left", "Ratio", "Seeds and peers"];
pub const STATES: [(&str, &str); 10] = [("all", "All"), ("down", "Downloading"), ("seed", "Seeding"), ("done", "Finished"), ("stop", "Stopped"), ("active", "Active"), ("idle", "Not active"), ("stall", "Stalled"), ("check", "Checking"), ("error", "With errors")];

#[derive(Default)]
pub struct List { pub client: RefCell<Option<Arc<Client>>>, order: RefCell<Vec<(Text, u32)>>, pub picked: RefCell<HashSet<Text>>, note: ModelNotify, /** The numbers are old: speeds and times left would be lies. */ pub stale: std::cell::Cell<bool>, /** The layout shows more than one line of facts. */ pub rich: std::cell::Cell<bool>, /** How much the torrents that show hold together. */ pub size: std::cell::Cell<u64> }

pub fn tone(t: &Torrent) -> i32 { match t.state { State::Error => 4, _ if !t.error.is_empty() => 4, State::Stopped | State::Done => 0, State::Downloading | State::Metadata => 1, State::Seeding | State::Idle => 2, _ => 3 } }
/// Which of `STATES` a torrent belongs to, one bit each and in the same order.
fn groups(t: &Torrent) -> u16 {
    let (done, stop, bad, busy) = (t.complete(), t.stopped(), t.state == State::Error, t.dl + t.ul > 0);
    [true, !done && !stop && !bad, matches!(t.state, State::Seeding | State::Idle) || (done && t.state == State::Queued), done, stop, busy, !busy, matches!(t.state, State::Stalled | State::Idle), matches!(t.state, State::Checking | State::Moving), bad || !t.error.is_empty()].iter().enumerate().fold(0, |a, (i, x)| a | (*x as u16) << i)
}
/// Every line of the filter has to fit.
pub fn passes(t: &Torrent, f: &str) -> bool { f.split('\n').all(|f| fits(t, f)) }
/// What a line of the filter is about: "" for the status, or "cat", "tag" or "at".
pub fn about(f: &str) -> &str { f.split_once(':').map_or("", |x| x.0) }
/// The filter with one of its lines replaced; "all" as the new line only takes the old one out.
pub fn with(f: &str, what: &str, new: &str) -> String { let mut v: Vec<&str> = f.split('\n').filter(|x| *x != "all" && about(x) != what).collect(); if new != "all" { v.push(new) } if v.is_empty() { "all".into() } else { v.join("\n") } }
fn fits(t: &Torrent, f: &str) -> bool {
    match STATES.iter().position(|s| s.0 == f) {
        Some(i) => groups(t) >> i & 1 == 1,
        None => match f.split_once(':') { Some(("cat", c)) => &*t.category == c, Some(("tag", "")) => t.tags.is_empty(), Some(("tag", c)) => t.has_tag(c), Some(("at", c)) => &*t.tracker == c, _ => true },
    }
}
fn by_name(a: &str, b: &str) -> Ordering { a.chars().flat_map(|c| c.to_lowercase()).cmp(b.chars().flat_map(|c| c.to_lowercase())) }
fn compare(a: &Torrent, b: &Torrent, sort: i32) -> Ordering {
    let num = |x: f32, y: f32| y.partial_cmp(&x).unwrap_or(Ordering::Equal); let left = |t: &Torrent| if t.eta < 0 { i64::MAX } else { t.eta };
    match sort { 1 => by_name(&a.name, &b.name), 2 => b.state.cmp(&a.state), 3 => num(a.progress, b.progress), 4 => b.size.cmp(&a.size), 5 => b.dl.cmp(&a.dl), 6 => b.ul.cmp(&a.ul), 7 => left(a).cmp(&left(b)), 8 => num(a.ratio, b.ratio), 9 => (b.seeds + b.peers).cmp(&(a.seeds + a.peers)), _ => b.added.cmp(&a.added) }
}
pub fn item(t: &Torrent, sel: bool) -> Item {
    let peers = |n: i32, all: i32| if all >= 0 { format!("{n} ({all})") } else { n.to_string() };
    let status = if !t.error.is_empty() { t.error.to_string() } else if t.forced && matches!(t.state, State::Downloading | State::Seeding | State::Idle | State::Stalled) { format!("{}, forced", t.state.label()) } else { t.state.label().into() };
    Item { id: (&*t.id).into(), name: (&*t.name).into(), status: status.into(), tone: tone(t), progress: t.progress, size: if t.size == 0 { "".into() } else { fmt::bytes(t.size).into() }, done: fmt::percent(t.progress).into(), down: if t.dl > 0 { fmt::speed(t.dl).into() } else { "".into() }, up: if t.ul > 0 { fmt::speed(t.ul).into() } else { "".into() }, eta: if t.eta > 0 && !t.complete() && !t.stopped() { fmt::span(t.eta).into() } else { "".into() }, ratio: ratio(t.ratio).into(), peers: format!("{} / {}", peers(t.seeds, t.seeds_all), peers(t.peers, t.peers_all)).into(), tags: [&*t.category, &*t.tags].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(", ").into(), facts: "".into(), sel, ..Default::default() }
}
pub fn ratio(r: f32) -> String { if r < -1.5 || r > 9999. { "∞".into() } else if r < 0. { "0.00".into() } else { format!("{r:.2}") } }

impl List {
    pub fn ids(&self) -> Vec<Text> { self.order.borrow().iter().map(|x| x.0.clone()).collect() }
    pub fn place(&self, id: &str) -> Option<usize> { self.order.borrow().iter().position(|x| &*x.0 == id) }
    /// Works out which torrents show, and tells the screen only about places that differ.
    pub fn refresh(&self, filter: &str, find: &str, sort: i32, reverse: bool) {
        let mut new: Vec<(Text, u32)> = vec![];
        if let Some(c) = &*self.client.borrow() {
            let st = c.store.lock().unwrap(); let find = find.trim().to_lowercase(); let words: Vec<&str> = find.split_whitespace().collect();
            let mut v: Vec<&Torrent> = st.torrents.iter().filter(|t| (filter == "all" || passes(t, filter)) && (words.is_empty() || { let n = t.name.to_lowercase(); words.iter().all(|w| n.contains(w)) || *t.id == *find })).collect();
            v.sort_unstable_by(|a, b| { let o = compare(a, b, sort); let o = if reverse { o.reverse() } else { o }; o.then_with(|| by_name(&a.name, &b.name)).then_with(|| a.id.cmp(&b.id)) });
            self.size.set(v.iter().map(|t| t.size).sum()); new.extend(v.iter().map(|t| (t.id.clone(), t.rev)));
        }
        let old = self.order.replace(new); let new = self.order.borrow(); let same = old.len().min(new.len());
        let changed: Vec<usize> = (0..same).filter(|i| old[*i] != new[*i]).collect(); let (n, o) = (new.len(), old.len()); drop(new);
        if n < o { self.note.row_removed(n, o - n) } else if n > o { self.note.row_added(o, n - o) }
        for i in changed { self.note.row_changed(i) }
    }
    pub fn chosen_size(&self) -> u64 { let c = self.client.borrow(); let Some(c) = c.as_ref() else { return 0 }; let st = c.store.lock().unwrap(); self.picked.borrow().iter().filter_map(|i| st.get(i)).map(|t| t.size).sum() }
    pub fn touch(&self) { for i in 0..self.order.borrow().len() { self.note.row_changed(i) } }
    /// Forget chosen torrents that are gone.
    pub fn tidy(&self) -> usize { let mut p = self.picked.borrow_mut(); if !p.is_empty() && let Some(c) = &*self.client.borrow() { let st = c.store.lock().unwrap(); p.retain(|i| st.get(i).is_some()) } p.len() }
}
impl Model for List {
    type Data = Item;
    fn row_count(&self) -> usize { self.order.borrow().len() }
    fn row_data(&self, i: usize) -> Option<Item> { let o = self.order.borrow(); let id = &o.get(i)?.0; let c = self.client.borrow(); let st = c.as_ref()?.store.lock().unwrap(); Some(st.get(id).map(|t| {
        let mut i = item(t, self.picked.borrow().contains(id)); if self.stale.get() { i.down = "".into(); i.up = "".into(); i.eta = "".into() }
        if self.rich.get() {
            let n = |n: i32, all: i32| if all >= 0 { format!("{n} / {all}") } else { n.to_string() }; i.seeds = n(t.seeds, t.seeds_all).into(); i.leeches = n(t.peers, t.peers_all).into(); i.got = fmt::bytes(t.downloaded).into(); i.given = fmt::bytes(t.uploaded).into(); i.added = fmt::date(t.added).split(',').next().unwrap_or("").into();
            let hue = |s: &str| s.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) as i32 & 0xffff; let mut c: Vec<Chip> = vec![]; if !t.category.is_empty() { c.push(Chip { text: (&*t.category).into(), hue: hue(&t.category) % 6, cat: true }) } let tags: Vec<&str> = t.tags.split(',').map(str::trim).filter(|x| !x.is_empty()).collect(); c.extend(tags.iter().take(3).map(|x| Chip { text: (*x).into(), hue: hue(x) % 6, cat: false })); if tags.len() > 3 { c.push(Chip { text: format!("+{}", tags.len() - 3).into(), hue: -1, cat: false }) } if !c.is_empty() { i.chips = slint::ModelRc::new(slint::VecModel::from(c)) } i.facts = format!("Ratio {}  ·  {} seeds  ·  {} peers  ·  added {}", i.ratio, t.seeds, t.peers, fmt::date(t.added).split(',').next().unwrap_or("")).into() } i
    }).unwrap_or_default()) }
    fn model_tracker(&self) -> &dyn ModelTracker { &self.note }
    fn as_any(&self) -> &dyn core::any::Any { self }
}

/// Everything there is to filter by, with how many torrents each has.
pub fn sides(c: &Client, now: &str) -> Vec<Side> {
    let st = c.store.lock().unwrap(); let mut n = [0usize; 10]; let (mut cats, mut tags, mut at) = (BTreeMap::<&str, usize>::new(), BTreeMap::<&str, usize>::new(), BTreeMap::<&str, usize>::new());
    for k in st.categories.keys() { cats.insert(k, 0); } for k in &st.tags { tags.insert(k, 0); }
    for t in &st.torrents {
        let g = groups(t); for (i, n) in n.iter_mut().enumerate() { *n += (g >> i & 1) as usize }
        *cats.entry(&t.category).or_default() += 1; if t.tags.is_empty() { *tags.entry("").or_default() += 1 } else { for x in t.tags.split(',') { *tags.entry(x.trim()).or_default() += 1 } } if !t.tracker.is_empty() { *at.entry(&t.tracker).or_default() += 1 }
    }
    let s = |key: String, name: &str, count: usize, on: bool| Side { key: key.into(), name: name.into(), count: count.to_string().into(), head: false, on }; let is = |k: &str| now.split('\n').any(|x| x == k); let h = |name: &str| Side { key: "".into(), name: name.into(), count: "".into(), head: true, on: false };
    let mut o = vec![h("Status")]; o.extend(STATES.iter().zip(n).map(|((k, l), n)| s((*k).into(), l, n, is(k))));
    let mut add = |title: &str, pre: &str, none: &str, m: &BTreeMap<&str, usize>| if m.keys().any(|k| !k.is_empty()) { o.push(h(title)); for (k, c) in m { let key = format!("{pre}:{k}"); let on = is(&key); o.push(s(key, if k.is_empty() { none } else { k }, *c, on)) } };
    if c.kind() == rustyremote_core::Kind::Qbittorrent { add("Categories", "cat", "No category", &cats); add("Tags", "tag", "No tags", &tags) } else { add("Labels", "tag", "No labels", &tags) }
    add("Trackers", "at", "", &at); o
}
pub fn filter_name(f: &str) -> String { f.split('\n').map(one_name).collect::<Vec<_>>().join(", ") }
fn one_name(f: &str) -> String { STATES.iter().find(|x| x.0 == f).map(|x| x.1.to_string()).unwrap_or_else(|| match f { "cat:" => "No category".into(), "tag:" => "Not tagged".into(), _ => f.split_once(':').map_or(f, |x| x.1).to_string() }) }
#[cfg(test)]
mod filter_tests {
    use super::*;
    #[test] fn parts_of_the_filter_add_up() {
        assert_eq!(with("all", "", "down"), "down"); let f = with("down", "cat", "cat:linux"); assert_eq!(f, "down\ncat:linux"); assert_eq!(with(&f, "", "seed"), "cat:linux\nseed"); assert_eq!(with(&f, "cat", "all"), "down"); assert_eq!(with("cat:a", "cat", "all"), "all"); assert_eq!(filter_name(&f), "Downloading, linux");
        let mut t = Torrent::default(); t.category = "linux".into(); t.state = State::Downloading; assert!(passes(&t, &f)); assert!(!passes(&t, "down\ncat:other")); assert!(!passes(&t, "stop\ncat:linux")); assert!(passes(&t, "all"));
    }
}
