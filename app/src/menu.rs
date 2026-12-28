//! Menus that open where the mouse is, with one level of menus beside them.
use crate::{Choice, ui::Ui};
use slint::{ModelRc, SharedString, VecModel};
use std::rc::Rc;

/// The pictures, numbered as in `Ic.of`.
pub mod pic { pub const NONE: i32 = 0; pub const PLAY: i32 = 1; pub const STOP: i32 = 2; pub const BIN: i32 = 3; pub const BOLT: i32 = 4; pub const INFO: i32 = 5; pub const TOOLS: i32 = 6; pub const QUEUE: i32 = 7; pub const TAG: i32 = 8; pub const LABEL: i32 = 9; pub const SLOW: i32 = 10; pub const COPY: i32 = 11; pub const SAVE: i32 = 12; pub const BOX_ON: i32 = 13; pub const FOLDER: i32 = 14; pub const PENCIL: i32 = 15; pub const TICK: i32 = 16; pub const HORN: i32 = 17; pub const MAGNET: i32 = 18; pub const ADD: i32 = 19; pub const SORT: i32 = 20; pub const LIST: i32 = 21; pub const DOWN: i32 = 22; pub const UP: i32 = 23; pub const REFRESH: i32 = 24; pub const CLOSE: i32 = 25; pub const SERVER: i32 = 26; pub const LOG: i32 = 27; }

#[derive(Clone)]
pub struct Entry { pub key: String, pub show: Choice, pub kids: Vec<Entry> }
pub fn it(key: &str, icon: i32, text: impl Into<SharedString>) -> Entry { Entry { key: key.into(), show: Choice { text: text.into(), icon, on: true, ..Default::default() }, kids: vec![] } }
pub fn line() -> Entry { let mut e = it("", 0, ""); e.show.line = true; e.show.on = false; e }
pub fn title(t: &str) -> Entry { let mut e = it("", 0, t); e.show.head = true; e.show.on = false; e }
impl Entry {
    pub fn value(mut self, v: impl Into<SharedString>) -> Self { self.show.value = v.into(); self }
    /// A box to tick.
    pub fn tick(mut self, on: bool) -> Self { self.show.tick = if on { 2 } else { 1 }; self }
    /// One of several, the one that's in use.
    pub fn now(mut self, on: bool) -> Self { self.show.tick = if on { 3 } else { 0 }; self }
    pub fn red(mut self) -> Self { self.show.danger = true; self }
    pub fn able(mut self, on: bool) -> Self { self.show.on = on; self }
    pub fn with(mut self, kids: Vec<Entry>) -> Self { self.show.sub = true; self.kids = kids; self }
}
type Then = Box<dyn FnOnce(&Rc<Ui>, &str)>;
pub struct Menu { list: Vec<Entry>, sub: Option<usize>, then: Then }
fn model(v: &[Entry]) -> ModelRc<Choice> { ModelRc::new(VecModel::from_iter(v.iter().map(|e| e.show.clone()))) }
/// As `MenuPanel` draws them.
fn tall(v: &[Entry]) -> i32 { v.iter().map(|e| if e.show.line { 9 } else if e.show.head { 30 } else { 34 }).sum::<i32>() + 12 }
fn step(v: &[Entry], from: i32, by: i32) -> i32 { let n = v.len() as i32; let mut i = from; for _ in 0..n { i = if i < 0 && by < 0 { n - 1 } else { (i + by).rem_euclid(n) }; if v[i as usize].show.on { return i } } from }

impl Ui {
    pub fn popup(&self, list: Vec<Entry>, then: impl FnOnce(&Rc<Ui>, &str) + 'static) {
        if list.is_empty() || self.late() { return } let now = list.iter().position(|e| e.show.tick == 3).map_or(-1, |n| n as i32);
        self.app(|a| { a.set_sub(ModelRc::default()); a.set_sub_of(-1); a.set_sub_at(-1); a.set_menu_at(now); a.set_menu_tall(tall(&list)); a.set_choices(model(&list)); a.set_menu_up(true); a.set_grab(a.get_grab() + 1) });
        *self.menu.borrow_mut() = Some(Menu { list, sub: None, then: Box::new(then) });
    }
    pub fn menu_close(&self) -> bool { let was = self.menu.take().is_some(); if was { self.app(|a| { a.set_menu_up(false); a.set_sub_of(-1); a.set_choices(ModelRc::default()); a.set_sub(ModelRc::default()) }) } was }
    /// The mouse, or a key, is at a line of the menu: whatever belongs beside it opens.
    pub fn menu_over(&self, beside: bool, n: i32) {
        let mut g = self.menu.borrow_mut(); let Some(m) = g.as_mut() else { return }; if beside { return self.app(|a| a.set_sub_at(n)) }
        let Some(e) = m.list.get(n.max(0) as usize) else { return }; let want = (e.show.sub && e.show.on).then_some(n as usize);
        self.app(|a| { a.set_menu_at(if e.show.on { n } else { -1 }); if m.sub != want { a.set_sub_at(-1); if want.is_some() { a.set_sub_tall(tall(&e.kids)); a.set_sub(model(&e.kids)); let y: i32 = tall(&m.list[..n as usize]) - 12; a.set_sub_y(y) } a.set_sub_of(want.map_or(-1, |x| x as i32)) } }); m.sub = want;
    }
    pub fn menu_pick(self: &Rc<Self>, beside: bool, n: i32) {
        let key = { let g = self.menu.borrow(); let Some(m) = g.as_ref() else { return }; let v = if beside { let Some(s) = m.sub else { return }; &m.list[s].kids } else { &m.list }; let Some(e) = v.get(n.max(0) as usize).filter(|e| e.show.on) else { return }; if e.show.sub { None } else { Some(e.key.clone()) } };
        let Some(key) = key else { return self.menu_over(false, n) }; let m = self.menu.take(); self.app(|a| { a.set_menu_up(false); a.set_sub_of(-1) }); if let Some(m) = m { (m.then)(self, &key) }
    }
    /// Whether the key meant something to an open menu. While one is open they all do.
    pub fn menu_key(self: &Rc<Self>, k: &str) -> bool {
        if self.menu.borrow().is_none() { return false } let (at, sub_at, sub_of) = self.app(|a| (a.get_menu_at(), a.get_sub_at(), a.get_sub_of())); let beside = sub_of >= 0 && sub_at >= 0;
        let by = match k { "down" => 1, "up" => -1, _ => 0 };
        if by != 0 { let g = self.menu.borrow(); let m = g.as_ref().unwrap(); let n = if beside { step(&m.list[sub_of as usize].kids, sub_at, by) } else { step(&m.list, at, by) }; drop(g); if beside { self.app(|a| a.set_sub_at(n)) } else { self.app(|a| { a.set_menu_at(n); a.set_sub_of(-1) }); if let Some(m) = self.menu.borrow_mut().as_mut() { m.sub = None } } return true }
        match k {
            "right" | "enter" if !beside => { let sub = self.menu.borrow().as_ref().and_then(|m| m.list.get(at.max(0) as usize)).is_some_and(|e| e.show.sub && e.show.on); if sub { self.menu_over(false, at); let n = self.menu.borrow().as_ref().map_or(-1, |m| step(&m.list[at as usize].kids, -1, 1)); self.app(|a| a.set_sub_at(n)) } else if k == "enter" && at >= 0 { self.menu_pick(false, at) } }
            "enter" => self.menu_pick(true, sub_at), "left" if beside => self.app(|a| a.set_sub_at(-1)), "escape" => { self.menu_close(); } _ => (),
        } true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn keys_skip_what_cant_be_chosen() { let v = vec![title("T"), it("a", 0, "A"), line(), it("b", 0, "B"), it("c", 0, "C").able(false)]; assert_eq!(step(&v, -1, 1), 1); assert_eq!(step(&v, 1, 1), 3); assert_eq!(step(&v, 3, 1), 1); assert_eq!(step(&v, -1, -1), 3); assert_eq!(step(&v, 1, -1), 3); assert_eq!(step(&[line()], -1, 1), -1); assert_eq!(tall(&v), 30 + 34 * 3 + 9 + 12); }
}
