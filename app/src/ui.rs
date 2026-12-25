//! Holds the screen together: which server, which page, and what happens when something is touched.
use crate::{App, Main, Row, list::{self, List}, pages, platform, server, torrent};
use rustyremote_core::{Act, Client, Kind, Text, config::{Profile, Settings}, fmt, http::{Error, Res}, update::Update};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::{any::Any, cell::{Cell, RefCell}, collections::HashMap, path::PathBuf, rc::Rc, sync::{Arc, Condvar, Mutex}, time::{Duration, Instant}};

/// One page: what it shows, and what its parts do.
#[allow(unused_variables)]
pub trait Screen {
    fn title(&self) -> String;
    fn sub(&self, ui: &Rc<Ui>) -> String { String::new() }
    fn tabs(&self) -> Vec<&'static str> { vec![] }
    /// The big button at the bottom.
    fn button(&self) -> String { String::new() }
    /// The small button at the top: "more", "add", "copy", "refresh", "save" or "bin".
    fn extra(&self) -> &'static str { "" }
    fn progress(&self, ui: &Rc<Ui>) -> f32 { -1. }
    fn rows(&self, ui: &Rc<Ui>, tab: usize) -> Vec<Row>;
    /// The page or the tab has just been opened.
    fn load(self: Rc<Self>, ui: &Rc<Ui>, tab: usize) {}
    /// The server has just been asked for news.
    fn tick(self: Rc<Self>, ui: &Rc<Ui>, tab: usize) {}
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, key: &str) {}
    fn menu(self: Rc<Self>, ui: &Rc<Ui>, key: &str) {}
    fn flip(self: Rc<Self>, ui: &Rc<Ui>, key: &str, on: bool) {}
    fn typed(self: Rc<Self>, ui: &Rc<Ui>, key: &str, text: &str) {}
    fn press(self: Rc<Self>, ui: &Rc<Ui>) {}
    fn press_extra(self: Rc<Self>, ui: &Rc<Ui>) {}
    /// False once what it shows has gone.
    fn alive(&self, ui: &Rc<Ui>) -> bool { true }
}
type Then<T> = Box<dyn FnOnce(&Rc<Ui>, T)>;
struct Open { page: Rc<dyn Screen>, tab: Cell<usize>, server: u64 }
struct Watch { client: Option<Arc<Client>>, every: u64, awake: bool, now: bool, stop: bool }
pub struct Ui {
    pub win: slint::Weak<Main>, pub dir: PathBuf, pub set: RefCell<Settings>, clients: RefCell<HashMap<u64, Arc<Client>>>, health: RefCell<HashMap<u64, (i32, String)>>,
    pub list: Rc<List>, rows: Rc<VecModel<Row>>, sides: Rc<VecModel<crate::Side>>, pages: RefCell<Vec<Open>>, filter: RefCell<String>, find: RefCell<String>, anchor: RefCell<Option<Text>>,
    choosing: RefCell<Option<Then<usize>>>, sure: RefCell<Option<Then<bool>>>, picking: RefCell<Option<Then<Vec<PathBuf>>>>, busy: Cell<usize>, seen: Cell<(u64, u32)>, watch: Arc<(Mutex<Watch>, Condvar)>, quiet: slint::Timer, turn: Cell<i32>,
    pub news: RefCell<Option<Update>>, pub fetching: Cell<bool>,
}
thread_local! { static UI: RefCell<Option<Rc<Ui>>> = const { RefCell::new(None) }; static LATER: RefCell<HashMap<u64, Then<Box<dyn Any>>>> = RefCell::new(HashMap::new()); }
pub fn ui() -> Option<Rc<Ui>> { UI.with(|u| u.borrow().clone()) }

pub fn open(dir: PathBuf) -> Main {
    let set = Settings::load(&dir); let win = Main::new().unwrap_or_else(|e| { eprintln!("Rusty Remote needs a screen to draw on: {e}"); std::process::exit(1) }); let watch = Arc::new((Mutex::new(Watch { client: None, every: set.every, awake: true, now: true, stop: false }), Condvar::new()));
    let ui = Rc::new(Ui { win: win.as_weak(), dir, set: RefCell::new(set), clients: Default::default(), health: Default::default(), list: Default::default(), rows: Default::default(), sides: Default::default(), pages: Default::default(), filter: RefCell::new("all".into()), find: Default::default(), anchor: Default::default(), choosing: Default::default(), sure: Default::default(), picking: Default::default(), busy: Cell::new(0), seen: Cell::new((0, 0)), watch: watch.clone(), quiet: Default::default(), turn: Cell::new(0), news: Default::default(), fetching: Cell::new(false) });
    UI.with(|u| *u.borrow_mut() = Some(ui.clone()));
    let a = win.global::<App>(); a.set_items(ModelRc::from(ui.list.clone())); a.set_rows(ModelRc::from(ui.rows.clone())); a.set_sides(ModelRc::from(ui.sides.clone()));
    macro_rules! on { ($at:ident($($x:ident),*) $u:ident => $e:expr) => { a.$at(move |$($x),*| if let Some($u) = self::ui() { $e; }) } }
    on!(on_do(k) u => u.act(&k)); on!(on_server(id) u => u.switch(id as u64)); on!(on_server_edit(id) u => u.edit_server(id as u64)); on!(on_open(id) u => u.open_torrent(&id)); on!(on_held(id) u => u.choose_one(&id));
    on!(on_chosen(id, ctrl, shift) u => u.choose_with(&id, ctrl, shift)); on!(on_side(k) u => u.set_filter(&k)); on!(on_look(t) u => { *u.find.borrow_mut() = t.to_string(); u.relist(true) }); on!(on_order(n) u => u.order(n));
    on!(on_tap(k) u => if let Some((p, _)) = u.top() { p.tap(&u, &k) }); on!(on_menu(k) u => if let Some((p, _)) = u.top() { p.menu(&u, &k) }); on!(on_flip(k, v) u => if let Some((p, _)) = u.top() { p.flip(&u, &k, v) });
    on!(on_typed(k, t) u => { u.remember(&k, &t); if let Some((p, _)) = u.top() { p.typed(&u, &k, &t) } }); on!(on_tab(n) u => u.to_tab(n as usize));
    on!(on_pick(n) u => { u.app(|a| a.set_sheet("".into())); let f = u.choosing.take(); if let (Some(f), true) = (f, n >= 0) { f(&u, n as usize) } });
    on!(on_answer(y) u => { let t = u.app(|a| { a.set_dialog("".into()); a.get_dialog_ticked() }); let f = u.sure.take(); if let (Some(f), true) = (f, y) { f(&u, t) } });
    { let s = ui.set.borrow(); a.set_compact(s.compact); a.set_sort(s.sort); a.set_reverse(s.reverse); win.global::<crate::T>().set_theme(s.theme); }
    std::thread::Builder::new().name("watch".into()).stack_size(512 << 10).spawn(move || look_out(watch)).expect("a thread");
    let first = ui.set.borrow().active().map(|p| p.id).unwrap_or(0); ui.switch(first); ui.maybe_update(); win
}
pub fn close() { UI.with(|u| if let Some(u) = u.borrow_mut().take() { u.watch.0.lock().unwrap().stop = true; u.watch.1.notify_all(); u.save(); }); LATER.with(|l| l.borrow_mut().clear()) }
/// Asks the server for news, at the chosen pace, only while someone can see the answer.
fn look_out(w: Arc<(Mutex<Watch>, Condvar)>) {
    let mut fails = 0u32; let mut last = 0u64; let mut done: Option<Instant> = None; let mut denied = false;
    loop {
        let c = {
            let mut g = w.0.lock().unwrap();
            loop {
                if g.stop { return }
                let id = g.client.as_ref().map(|c| c.profile.id).unwrap_or(0); if id != last { last = id; fails = 0; done = None; denied = false }
                if g.now { g.now = false; if g.awake && g.client.is_some() { break } continue }
                // A wrong password is never tried again by itself: qBittorrent bans whoever keeps trying.
                if !g.awake || g.client.is_none() || denied { g = w.1.wait(g).unwrap(); continue }
                let pause = Duration::from_secs(if fails > 0 { (g.every << fails.min(4)).clamp(g.every, 30.max(g.every)) } else { g.every }); let left = done.map_or(Duration::ZERO, |d| pause.saturating_sub(d.elapsed()));
                if left.is_zero() { break } g = w.1.wait_timeout(g, left).unwrap().0;
            }
            g.client.clone().unwrap()
        };
        let first = c.store.lock().unwrap().rev == 0; let r = c.poll(); if first { platform::give_back() } fails = if r.is_ok() { 0 } else { fails + 1 }; denied = matches!(r, Err(Error::Denied(_))); done = Some(Instant::now()); let id = c.profile.id;
        let _ = slint::invoke_from_event_loop(move || if let Some(u) = ui() { u.polled(id, r) });
    }
}
pub fn set_visible(on: bool) { if let Some(u) = ui() { { let mut g = u.watch.0.lock().unwrap(); g.awake = on; g.now = on; } u.watch.1.notify_all(); if on { u.maybe_update() } else { platform::give_back(); u.save(); if let Some(c) = u.client() { c.store.lock().unwrap().tidy() } } } }
/// One step back. False when there's nowhere left to go.
pub fn back() -> bool {
    let Some(u) = ui() else { return false }; let a = |f: &dyn Fn(&App) -> bool| u.app(|a| f(&a));
    if a(&|a| !a.get_dialog().is_empty()) { u.app(|a| a.set_dialog("".into())); u.sure.take(); } else if a(&|a| !a.get_sheet().is_empty()) { u.app(|a| a.set_sheet("".into())); u.choosing.take(); } else if !u.pages.borrow().is_empty() { u.pop() } else if !u.list.picked.borrow().is_empty() { u.clear() } else if !u.find.borrow().is_empty() { u.app(|a| a.set_find("".into())); u.find.borrow_mut().clear(); u.relist(true) } else if *u.filter.borrow() != "all" { u.set_filter("all") } else { return false } true
}
pub fn picked(v: Vec<PathBuf>) { if let Some(u) = ui() && let Some(f) = u.picking.take() && !v.is_empty() { f(&u, v) } }
/// A magnet link, web address or .torrent file from outside the app.
pub fn arrived(what: String) { if let Some(u) = ui() { if u.client().is_none() { return u.say("Add a server first, then open that link again.") } server::add(&u, &what) } }
pub fn install_failed(why: String) { if let Some(u) = ui() { u.fetching.set(false); u.say(if why.is_empty() { "The update wasn't installed.".to_string() } else { format!("The update couldn't be installed: {why}") }); u.show() } }

impl Ui {
    pub fn app<R>(&self, f: impl FnOnce(App) -> R) -> R { let w = self.win.upgrade().expect("the window outlives its pages"); f(w.global::<App>()) }
    pub fn wide(&self) -> bool { self.app(|a| a.get_wide()) }
    pub fn client(&self) -> Option<Arc<Client>> { self.list.client.borrow().clone() }
    pub fn kind(&self) -> Kind { self.client().map(|c| c.kind()).unwrap_or_default() }
    pub fn save(&self) { if let Err(e) = self.set.borrow().save(&self.dir) { self.say(format!("The settings couldn't be saved ({e}).")) } }
    pub fn say(&self, t: impl Into<SharedString>) { let t = t.into(); let long = 2500 + t.len() as u64 * 45; self.app(|a| a.set_toast(t)); let w = self.win.clone(); self.quiet.start(slint::TimerMode::SingleShot, Duration::from_millis(long.min(9000)), move || if let Some(w) = w.upgrade() { w.global::<App>().set_toast("".into()) }) }
    pub fn copy(&self, t: &str) { platform::copy(t); self.say("Copied") }

    // Work that takes time happens on another thread; what follows it happens back here.
    pub fn job<T: Send + 'static>(self: &Rc<Self>, shown: bool, work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&Rc<Ui>, T) + 'static) {
        thread_local!(static N: Cell<u64> = const { Cell::new(0) }); let n = N.with(|n| { n.set(n.get() + 1); n.get() });
        if shown { self.busy.set(self.busy.get() + 1); self.app(|a| a.set_page_busy(true)) }
        LATER.with(|l| l.borrow_mut().insert(n, Box::new(move |u: &Rc<Ui>, x: Box<dyn Any>| { if shown { u.busy.set(u.busy.get() - 1); u.app(|a| a.set_page_busy(u.busy.get() > 0)) } if let Ok(x) = x.downcast::<T>() { then(u, *x) } })));
        let ok = std::thread::Builder::new().name("job".into()).stack_size(512 << 10).spawn(move || { let r = work(); let _ = slint::invoke_from_event_loop(move || if let (Some(u), Some(f)) = (ui(), LATER.with(|l| l.borrow_mut().remove(&n))) { f(&u, Box::new(r)) }); });
        if ok.is_err() { self.say("The device is out of memory.") }
    }
    /// Asks the current server something, and says so if that fails.
    pub fn ask<T: Send + 'static>(self: &Rc<Self>, work: impl FnOnce(&Client) -> Res<T> + Send + 'static, then: impl FnOnce(&Rc<Ui>, T) + 'static) { let Some(c) = self.client() else { return self.say("Add a server first.") }; self.job(true, move || work(&c), move |u, r| match r { Ok(x) => then(u, x), Err(e) => { u.say(e.to_string()); u.show() } }) }
    /// The same without showing that it's busy, for things refreshed all the time.
    pub fn peek<T: Send + 'static>(self: &Rc<Self>, work: impl FnOnce(&Client) -> Res<T> + Send + 'static, then: impl FnOnce(&Rc<Ui>, T) + 'static) { if let Some(c) = self.client() { let id = c.profile.id; self.job(false, move || work(&c), move |u, r| if let Ok(x) = r && u.client().is_some_and(|c| c.profile.id == id) { then(u, x) }) } }
    /// Does something to torrents, then looks at the result at once.
    pub fn deed(self: &Rc<Self>, ids: Vec<Text>, a: Act, said: &'static str) { self.ask(move |c| c.act(&ids, &a), move |u, _| { if !said.is_empty() { u.say(said) } u.poke() }) }
    pub fn poke(&self) { self.watch.0.lock().unwrap().now = true; self.watch.1.notify_all() }

    pub fn choose(&self, title: &str, options: Vec<String>, on: Option<usize>, then: impl FnOnce(&Rc<Ui>, usize) + 'static) { *self.choosing.borrow_mut() = Some(Box::new(then)); self.app(|a| { a.set_picks(ModelRc::new(VecModel::from_iter(options.into_iter().map(SharedString::from)))); a.set_sheet_on(on.map_or(-1, |x| x as i32)); a.set_sheet(title.into()) }) }
    pub fn confirm(&self, title: &str, text: &str, yes: &str, tick: &str, then: impl FnOnce(&Rc<Ui>, bool) + 'static) { *self.sure.borrow_mut() = Some(Box::new(then)); self.app(|a| { a.set_dialog_text(text.into()); a.set_dialog_yes(yes.into()); a.set_dialog_danger(true); a.set_dialog_tick(tick.into()); a.set_dialog_ticked(false); a.set_dialog(title.into()) }) }
    pub fn files(&self, many: bool, then: impl FnOnce(&Rc<Ui>, Vec<PathBuf>) + 'static) { *self.picking.borrow_mut() = Some(Box::new(then)); platform::pick(many) }
    /// Hands a file over to the person.
    pub fn keep(self: &Rc<Self>, name: String, data: Vec<u8>) { self.job(true, move || platform::keep(&name, &data).map(|w| (name, w)), |u, r| u.say(match r { Ok((n, w)) => format!("Saved {n} in {w}"), Err(e) => format!("The file couldn't be saved ({e}).") })) }

    // Pages.
    fn top(&self) -> Option<(Rc<dyn Screen>, usize)> { self.pages.borrow().last().map(|p| (p.page.clone(), p.tab.get())) }
    pub fn push(self: &Rc<Self>, page: Rc<dyn Screen>) { self.pages.borrow_mut().push(Open { page: page.clone(), tab: Cell::new(0), server: self.client().map_or(0, |c| c.profile.id) }); self.turn.set(self.turn.get() + 1); self.fresh(); page.load(self, 0) }
    /// Starts over with this page. In a wide window the list stays beside it, so pages would pile up otherwise.
    pub fn start(self: &Rc<Self>, page: Rc<dyn Screen>) { self.pages.borrow_mut().clear(); self.push(page) }
    pub fn pop(self: &Rc<Self>) { self.pages.borrow_mut().pop(); self.turn.set(self.turn.get() + 1); self.fresh(); if let Some((p, t)) = self.top() { p.load(self, t) } }
    pub fn to_tab(self: &Rc<Self>, n: usize) { if let Some(o) = self.pages.borrow().last() { o.tab.set(n) } self.turn.set(self.turn.get() + 1); self.fresh(); if let Some((p, _)) = self.top() { p.load(self, n) } }
    pub fn tab(&self) -> usize { self.top().map_or(0, |t| t.1) }
    pub fn has_page(&self) -> bool { !self.pages.borrow().is_empty() }
    pub fn reload(self: &Rc<Self>, tab: usize) { if let Some((p, _)) = self.top() { p.load(self, tab) } }
    pub fn is_top(&self, p: &Rc<impl Screen + ?Sized>) -> bool { self.top().is_some_and(|(t, _)| std::ptr::addr_eq(Rc::as_ptr(&t), Rc::as_ptr(p))) }
    /// Draws the page from nothing.
    pub fn fresh(self: &Rc<Self>) { self.paint(true) }
    /// Draws what changed.
    pub fn show(self: &Rc<Self>) { self.paint(false) }
    fn paint(self: &Rc<Self>, all: bool) {
        let Some((p, tab)) = self.top() else { self.app(|a| a.set_page(false)); self.rows.set_vec(vec![]); return };
        let rows = p.rows(self, tab); let tabs = p.tabs();
        self.app(|a| {
            let set = |now: SharedString, new: String, f: &dyn Fn(SharedString)| if now != new.as_str() { f(new.into()) };
            set(a.get_page_title(), p.title(), &|x| a.set_page_title(x)); set(a.get_page_sub(), p.sub(self), &|x| a.set_page_sub(x)); set(a.get_page_button(), p.button(), &|x| a.set_page_button(x)); set(a.get_page_extra(), p.extra().into(), &|x| a.set_page_extra(x));
            if a.get_tabs().row_count() != tabs.len() || a.get_tabs().iter().zip(&tabs).any(|(x, y)| x != *y) { a.set_tabs(ModelRc::new(VecModel::from_iter(tabs.iter().map(|t| SharedString::from(*t))))) }
            a.set_page_tab(tab as i32); a.set_page_progress(p.progress(self)); a.set_page_kind(self.turn.get()); a.set_page(true)
        });
        // Boxes being typed in keep their own text, so when boxes come, go or move, everything is made anew.
        let boxes = |r: &Row| matches!(r.kind, 3 | 11); let m = &self.rows;
        if all || m.iter().filter(boxes).map(|r| r.key).ne(rows.iter().filter(|r| boxes(r)).map(|r| r.key.clone())) || m.iter().zip(&rows).any(|(a, b)| (boxes(&a) || boxes(b)) && a.key != b.key) { return m.set_vec(rows) }
        let (old, new) = (m.row_count(), rows.len()); for (i, r) in rows.into_iter().enumerate() { if i >= old { m.push(r) } else if m.row_data(i).as_ref() != Some(&r) { m.set_row_data(i, r) } } for i in (new..old).rev() { m.remove(i); }
    }
    fn remember(&self, key: &str, text: &str) { if let Some((i, mut r)) = self.rows.iter().enumerate().find(|(_, r)| r.key == key && matches!(r.kind, 3 | 11)) { r.value = text.into(); self.rows.set_row_data(i, r) } }

    // Servers.
    pub fn switch(self: &Rc<Self>, id: u64) {
        let p = self.set.borrow().profiles.iter().find(|p| p.id == id).cloned().or_else(|| self.set.borrow().active().cloned()); let changed = self.client().map(|c| c.profile.id) != p.as_ref().map(|p| p.id);
        if changed { self.list.picked.borrow_mut().clear(); *self.filter.borrow_mut() = "all".into(); self.pages.borrow_mut().retain(|o| o.server == 0); if self.pages.borrow().is_empty() { self.app(|a| a.set_page(false)) } }
        let c = p.map(|p| { self.set.borrow_mut().active = p.id; let mut m = self.clients.borrow_mut(); let old = m.get(&p.id).filter(|c| c.profile == p).cloned(); old.unwrap_or_else(|| { let c = Arc::new(Client::new(&p)); m.insert(p.id, c.clone()); c }) });
        *self.list.client.borrow_mut() = c.clone(); { let mut g = self.watch.0.lock().unwrap(); g.client = c; g.now = true; g.every = self.set.borrow().every } self.watch.1.notify_all(); self.seen.set((u64::MAX, 0)); self.relist(true); self.chips(); if changed { self.save(); self.show() }
    }
    pub fn pace(&self) { let mut g = self.watch.0.lock().unwrap(); g.every = self.set.borrow().every; g.now = true; drop(g); self.watch.1.notify_all() }
    fn chips(&self) {
        let s = self.set.borrow(); let now = self.client().map_or(0, |c| c.profile.id); let h = self.health.borrow();
        let v: Vec<crate::Server> = s.profiles.iter().map(|p| crate::Server { id: p.id as i32, name: p.title().into(), kind: if p.kind == Kind::Qbittorrent { 1 } else { 2 }, state: h.get(&p.id).map_or(0, |x| x.0), active: p.id == now }).collect();
        self.app(|a| if a.get_servers().iter().ne(v.iter().cloned()) { a.set_servers(ModelRc::new(VecModel::from(v))) });
        if let Some(w) = self.win.upgrade() { w.global::<crate::T>().set_kind(self.client().map_or(0, |c| if c.kind() == Kind::Qbittorrent { 1 } else { 2 })) }
        let trouble = h.get(&now).filter(|x| x.0 == 2).map(|x| x.1.clone()).unwrap_or_default(); let ready = h.get(&now).is_some_and(|x| x.0 == 1) || self.client().is_some_and(|c| c.store.lock().unwrap().rev > 0); self.app(|a| { a.set_trouble(trouble.into()); a.set_ready(ready) })
    }
    pub fn put_server(self: &Rc<Self>, p: Profile) { { let mut s = self.set.borrow_mut(); if let Some(x) = s.profiles.iter_mut().find(|x| x.id == p.id) { *x = p.clone() } else { s.profiles.push(p.clone()) } } self.clients.borrow_mut().remove(&p.id); self.health.borrow_mut().remove(&p.id); self.switch(p.id); self.save() }
    pub fn drop_server(self: &Rc<Self>, id: u64) { self.set.borrow_mut().profiles.retain(|p| p.id != id); self.clients.borrow_mut().remove(&id); self.health.borrow_mut().remove(&id); let n = self.set.borrow().profiles.first().map_or(0, |p| p.id); self.switch(n); self.save(); self.chips() }
    fn edit_server(self: &Rc<Self>, id: u64) { let p = self.set.borrow().profiles.iter().find(|p| p.id == id).cloned(); if let Some(p) = p { pages::server_form(self, p) } }

    fn polled(self: &Rc<Self>, id: u64, r: Res<()>) {
        let h = match &r { Ok(()) => (1, String::new()), Err(e) => (2, e.to_string()) }; let was = self.health.borrow_mut().insert(id, h.clone()); if was != Some(h) { self.chips() }
        let Some(c) = self.client().filter(|c| c.profile.id == id) else { return };
        if r.is_ok() {
            let done = std::mem::take(&mut c.store.lock().unwrap().finished); match done.len() { 0 => (), 1 => self.say(format!("Finished: {}", done[0])), n => self.say(format!("{n} torrents finished")) }
            self.relist(false); if let Some((p, t)) = self.top() { if p.alive(self) { p.tick(self, t); self.show() } else { self.pop() } }
        } else if matches!(r, Err(Error::Offline(_))) { self.app(|a| { a.set_down("–".into()); a.set_up("–".into()) }) }
    }
    /// Brings the list up to date, if there's anything new or `must`.
    pub fn relist(self: &Rc<Self>, must: bool) {
        let c = self.client(); let now = c.as_ref().map_or((0, 0), |c| (c.profile.id, c.store.lock().unwrap().rev)); if !must && self.seen.get() == now { return } self.seen.set(now);
        let f = self.filter.borrow().clone(); { let s = self.set.borrow(); self.list.refresh(&f, &self.find.borrow(), s.sort, s.reverse) } let chosen = self.list.tidy();
        let t = c.as_ref().map(|c| c.store.lock().unwrap().totals.clone()).unwrap_or_default(); let n = self.list.row_count(); let all = c.as_ref().map_or(0, |c| c.store.lock().unwrap().torrents.len());
        let empty = if self.set.borrow().profiles.is_empty() { "Control qBittorrent and Transmission from here.\nStart by adding a server." } else if now.1 == 0 { "Connecting…" } else if all == 0 { "No torrents on this server yet." } else { "Nothing matches." };
        let mut foot = vec![]; if let Some(c) = &c && now.1 > 0 { foot.push(format!("{} {}", c.kind().name(), t.version)); foot.push(if n == all { format!("{all} torrents") } else { format!("{n} of {all} torrents") }); if t.free > 0 { foot.push(format!("{} free", fmt::bytes(t.free as u64))) } if c.kind() == Kind::Qbittorrent { foot.push(match t.connection.as_str() { "firewalled" => "Firewalled".into(), "disconnected" => "Not connected to peers".into(), _ => format!("{} DHT nodes", t.dht) }) } }
        self.app(|a| { a.set_down(fmt::speed(t.dl).into()); a.set_up(fmt::speed(t.ul).into()); a.set_slow(t.slow); a.set_foot(foot.join("   ·   ").into()); a.set_empty(if n == 0 { empty.into() } else { "".into() }); a.set_selected(chosen as i32); a.set_filter_name(list::filter_name(&f).into()) });
        if self.wide() { let v = c.map(|c| list::sides(&c, &f)).unwrap_or_default(); let m = &self.sides; if m.row_count() != v.len() { m.set_vec(v) } else { for (i, s) in v.into_iter().enumerate() { if m.row_data(i).as_ref() != Some(&s) { m.set_row_data(i, s) } } } }
    }
    pub fn set_filter(self: &Rc<Self>, f: &str) { if f.is_empty() { return } *self.filter.borrow_mut() = f.into(); self.clear(); self.relist(true) }
    fn order(self: &Rc<Self>, n: i32) { { let mut s = self.set.borrow_mut(); if s.sort == n { s.reverse = !s.reverse } else { s.sort = n; s.reverse = false } self.app(|a| { a.set_sort(s.sort); a.set_reverse(s.reverse) }) } self.relist(true); self.save() }

    // Choosing torrents.
    fn open_torrent(self: &Rc<Self>, id: &str) { self.start(torrent::Detail::new(id.into())) }
    fn choose_one(self: &Rc<Self>, id: &str) { { let mut p = self.list.picked.borrow_mut(); let t: Text = id.into(); if !p.remove(&t) { p.insert(t.clone()); } *self.anchor.borrow_mut() = Some(t) } self.chosen_changed() }
    fn choose_with(self: &Rc<Self>, id: &str, ctrl: bool, shift: bool) {
        if ctrl { return self.choose_one(id) } let t: Text = id.into();
        if shift { let a = self.anchor.borrow().clone().unwrap_or(t.clone()); if let (Some(x), Some(y)) = (self.list.place(&a), self.list.place(id)) { let ids = self.list.ids(); self.list.picked.borrow_mut().extend(ids[x.min(y)..=x.max(y)].iter().cloned()) } } else if !self.list.picked.borrow().contains(&t) { let mut p = self.list.picked.borrow_mut(); p.clear(); p.insert(t.clone()); *self.anchor.borrow_mut() = Some(t) }
        self.chosen_changed()
    }
    fn chosen_changed(&self) { let n = self.list.picked.borrow().len(); self.app(|a| a.set_selected(n as i32)); self.list.touch() }
    pub fn clear(&self) { if !self.list.picked.borrow().is_empty() { self.list.picked.borrow_mut().clear(); self.chosen_changed() } }
    pub fn chosen(&self) -> Vec<Text> { self.list.picked.borrow().iter().cloned().collect() }

    pub fn act(self: &Rc<Self>, k: &str) {
        match k {
            "back" => { back(); } "page-button" => if let Some((p, _)) = self.top() { if self.busy.get() == 0 && !p.button().is_empty() { p.press(self) } }, "page-extra" => if let Some((p, _)) = self.top() { p.press_extra(self) }, "quiet" => self.app(|a| a.set_toast("".into())),
            "clear" => self.clear(), "all" => { let ids = self.list.ids(); let mut p = self.list.picked.borrow_mut(); let every = ids.iter().all(|i| p.contains(i)); p.clear(); if !every { p.extend(ids) } drop(p); self.chosen_changed() }
            "start" => { self.deed(self.chosen(), Act::Start, "Started"); self.clear() } "stop" => { self.deed(self.chosen(), Act::Stop, "Stopped"); self.clear() } "delete" => torrent::remove(self, self.chosen()), "actions" => torrent::actions(self, self.chosen()),
            "add" => server::add(self, ""), "tools" => self.start(Rc::new(pages::Tools)), "servers" => self.start(Rc::new(pages::Servers)), "new-server" => pages::server_form(self, pages::blank_server(self)), "fix" => { let id = self.client().map_or(0, |c| c.profile.id); self.edit_server(id) }
            "slow" => { let on = !self.app(|a| a.get_slow()); self.ask(move |c| c.slow(on), move |u, _| { u.app(|a| a.set_slow(on)); u.say(if on { "Slow mode is on: the alternative limits apply" } else { "Slow mode is off" }); u.poke() }) }
            "sort" => { let now = self.set.borrow().sort; self.choose("Sort by (again to reverse)", list::SORTS.iter().map(|s| s.to_string()).collect(), Some(now as usize), |u, n| u.order(n as i32)) }
            "filters" => if let Some(c) = self.client() { let v = list::sides(&c, &self.filter.borrow()); let v: Vec<_> = v.into_iter().filter(|s| !s.head).collect(); let on = v.iter().position(|s| s.on); let kind = |k: &str| match k.split(':').next() { Some("cat") => "Category: ", Some("tag") => if c.kind() == Kind::Qbittorrent { "Tag: " } else { "Label: " }, Some("at") => "Tracker: ", _ => "" }; let names = v.iter().map(|s| format!("{}{} ({})", if s.key.contains(':') { kind(&s.key) } else { "" }, s.name, s.count)).collect(); let keys: Vec<String> = v.iter().map(|s| s.key.to_string()).collect(); self.choose("Show", names, on, move |u, n| u.set_filter(&keys[n])) },
            _ => (),
        }
    }
    fn maybe_update(self: &Rc<Self>) { let due = { let s = self.set.borrow(); s.auto_update && fmt::now() - s.last_check > 20 * 3600 }; if due { pages::look_for_update(self, false) } }
}

// Rows.
fn row(kind: i32, key: &str, title: impl Into<SharedString>) -> Row { Row { kind, key: key.into(), title: title.into(), progress: -1., on: kind == 5, ..Default::default() } }
pub fn head(t: impl Into<SharedString>) -> Row { row(0, "", t) }
pub fn fact(k: &str, v: impl Into<SharedString>) -> Row { let v = v.into(); Row { value: v.clone(), ..row(1, &format!("copy:{v}"), k) } }
pub fn flip(k: &str, t: &str, sub: &str, on: bool) -> Row { Row { sub: sub.into(), on, ..row(2, k, t) } }
pub fn text(k: &str, t: &str, v: &str, hint: &str) -> Row { Row { value: v.into(), hint: hint.into(), ..row(3, k, t) } }
pub fn choice(k: &str, t: &str, v: &str) -> Row { Row { value: v.into(), ..row(4, k, t) } }
pub fn button(k: &str, t: &str, tone: i32) -> Row { Row { tone, ..row(5, k, t) } }
pub fn link(k: &str, t: impl Into<SharedString>, sub: impl Into<SharedString>) -> Row { Row { sub: sub.into(), on: true, ..row(6, k, t) } }
pub fn item(k: &str, t: impl Into<SharedString>, sub: impl Into<SharedString>, v: impl Into<SharedString>) -> Row { Row { sub: sub.into(), value: v.into(), ..row(7, k, t) } }
pub fn note(t: impl Into<SharedString>) -> Row { row(8, "", t) }
pub fn code(t: impl Into<SharedString>) -> Row { row(9, "", t) }
pub fn picture(i: Image) -> Row { Row { picture: i, ..row(10, "", "") } }
/// Rows that copy themselves when touched, wherever they are.
pub fn copies(ui: &Rc<Ui>, key: &str) -> bool { if let Some(t) = key.strip_prefix("copy:") { ui.copy(t); true } else { false } }

/// Boxes to fill in, and a button.
#[derive(Clone)]
pub enum Is { Text, Number, Secret, Lines, Yes, Pick(Vec<(String, String)>), Head, Note, Button(i32), Fact, Link }
#[derive(Clone)]
pub struct Box1 { pub key: String, pub title: String, pub is: Is, pub value: String, pub hint: String }
pub fn bx(key: &str, title: &str, is: Is, value: impl Into<String>, hint: &str) -> Box1 { Box1 { key: key.into(), title: title.into(), is, value: value.into(), hint: hint.into() } }
type Go = Box<dyn Fn(&Rc<Ui>, &Rc<Form>)>;
type Touch = Box<dyn Fn(&Rc<Ui>, &Rc<Form>, &str)>;
pub struct Form { pub title: String, pub sub: String, pub button: String, pub boxes: RefCell<Vec<Box1>>, pub go: Go, /** A choice or switch changed, or a button was pressed. */ pub touch: Option<Touch>, pub files: RefCell<Vec<(String, Vec<u8>)>>, pub extra: &'static str, pub on_extra: Option<Go> }
impl Form {
    pub fn new(title: &str, button: &str, boxes: Vec<Box1>, go: impl Fn(&Rc<Ui>, &Rc<Form>) + 'static) -> Form { Form { title: title.into(), sub: String::new(), button: button.into(), boxes: RefCell::new(boxes), go: Box::new(go), touch: None, files: Default::default(), extra: "", on_extra: None } }
    pub fn get(&self, k: &str) -> String { self.boxes.borrow().iter().find(|b| b.key == k).map(|b| b.value.clone()).unwrap_or_default() }
    pub fn yes(&self, k: &str) -> bool { self.get(k) == "true" }
    pub fn set(&self, k: &str, v: &str) { if let Some(b) = self.boxes.borrow_mut().iter_mut().find(|b| b.key == k) { b.value = v.into() } }
    /// A whole number of zero or more; an empty box is zero.
    pub fn num(&self, k: &str) -> Result<i64, String> { let b = self.get(k); if b.trim().is_empty() { return Ok(0) } b.trim().parse::<i64>().ok().filter(|n| *n >= 0).ok_or_else(|| format!("“{}” should be a whole number.", self.boxes.borrow().iter().find(|b| b.key == k).map_or("", |b| &b.title))) }
    pub fn values(&self) -> Vec<(String, String)> { self.boxes.borrow().iter().map(|b| (b.key.clone(), b.value.clone())).collect() }
}
impl Screen for Form {
    fn title(&self) -> String { self.title.clone() }
    fn sub(&self, _: &Rc<Ui>) -> String { self.sub.clone() }
    fn button(&self) -> String { self.button.clone() }
    fn extra(&self) -> &'static str { self.extra }
    fn press_extra(self: Rc<Self>, ui: &Rc<Ui>) { if let Some(f) = &self.on_extra { f(ui, &self) } }
    fn rows(&self, _: &Rc<Ui>, _: usize) -> Vec<Row> {
        let mut first = true;
        self.boxes.borrow().iter().map(|b| match &b.is {
            Is::Text | Is::Number | Is::Secret => { let f = first; first = false; Row { input: match b.is { Is::Number => 1, Is::Secret => 2, _ => 0 }, focus: f && b.value.is_empty(), ..text(&b.key, &b.title, &b.value, &b.hint) } }
            Is::Lines => { let f = first; first = false; Row { kind: 11, focus: f && b.value.is_empty(), ..text(&b.key, &b.title, &b.value, &b.hint) } } Is::Yes => flip(&b.key, &b.title, &b.hint, b.value == "true"),
            Is::Pick(o) => choice(&b.key, &b.title, &o.iter().find(|x| x.0 == b.value).map_or(b.value.clone(), |x| x.1.clone())), Is::Head => head(&*b.title), Is::Note => note(&*b.title), Is::Button(t) => button(&b.key, &b.title, *t), Is::Fact => fact(&b.title, &*b.value), Is::Link => link(&b.key, &*b.title, &*b.hint),
        }).collect()
    }
    fn typed(self: Rc<Self>, _: &Rc<Ui>, k: &str, t: &str) { self.set(k, t) }
    fn flip(self: Rc<Self>, ui: &Rc<Ui>, k: &str, on: bool) { self.set(k, if on { "true" } else { "false" }); if let Some(f) = &self.touch { f(ui, &self, k) } ui.show() }
    fn tap(self: Rc<Self>, ui: &Rc<Ui>, k: &str) {
        if copies(ui, k) { return } let b = self.boxes.borrow().iter().find(|b| b.key == k).cloned(); let Some(b) = b else { return };
        if let Is::Pick(o) = b.is { let on = o.iter().position(|x| x.0 == b.value); let key = b.key.clone(); ui.choose(&b.title, o.iter().map(|x| x.1.clone()).collect(), on, move |u, n| { self.set(&key, &o[n].0); if let Some(f) = &self.touch { f(u, &self, &key) } u.show() }) } else if let Some(f) = &self.touch { f(ui, &self, k) }
    }
    fn press(self: Rc<Self>, ui: &Rc<Ui>) { (self.go)(ui, &self) }
}
/// Asks for one line of text.
pub fn prompt(ui: &Rc<Ui>, title: &str, label: &str, value: &str, button: &str, then: impl Fn(&Rc<Ui>, String) + 'static) { ui.push(Rc::new(Form::new(title, button, vec![bx("v", label, Is::Text, value, "")], move |u, f| { let v = f.get("v").trim().to_string(); u.pop(); then(u, v) }))) }
