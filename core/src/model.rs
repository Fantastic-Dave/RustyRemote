//! What both kinds of server have in common.
use std::{collections::{BTreeMap, HashMap, HashSet}, sync::Arc};

/// Text that many torrents share (folder, category, tracker) is kept once.
pub type Text = Arc<str>;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Kind { #[default] Qbittorrent, Transmission }
impl Kind {
    pub fn name(self) -> &'static str { match self { Kind::Qbittorrent => "qBittorrent", Kind::Transmission => "Transmission" } }
    pub fn port(self) -> u16 { match self { Kind::Qbittorrent => 8080, Kind::Transmission => 9091 } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, PartialOrd, Ord)]
pub enum State { #[default] Stopped, Done, Queued, Checking, Metadata, Stalled, Downloading, Seeding, Idle, Moving, Error }
impl State {
    pub fn label(self) -> &'static str {
        match self { State::Stopped => "Stopped", State::Done => "Finished", State::Queued => "Queued", State::Checking => "Checking", State::Metadata => "Getting details", State::Stalled => "Stalled", State::Downloading => "Downloading", State::Seeding => "Seeding", State::Idle => "Seeding, idle", State::Moving => "Moving", State::Error => "Error" }
    }
}

#[derive(Clone, Debug)]
pub struct Torrent {
    pub id: Text, pub name: Text, pub state: State, pub error: Text,
    pub progress: f32, pub ratio: f32, pub size: u64, pub left: u64, pub downloaded: u64, pub uploaded: u64,
    pub dl: u64, pub ul: u64, pub eta: i64, pub added: i64, pub finished: i64, pub activity: i64,
    pub seeds: i32, pub seeds_all: i32, pub peers: i32, pub peers_all: i32, pub queue: i32,
    /// Limits in bytes a second; 0 is none.
    pub dl_limit: i64, pub ul_limit: i64,
    pub category: Text, pub tags: Text, pub tracker: Text, pub path: Text,
    pub sequential: bool, pub first_last: bool, pub super_seed: bool, pub forced: bool, pub auto: bool, pub private: bool,
    /// Transmission's own number for it, which changes when the server restarts.
    pub number: i64, pub priority: i8,
    /// Rises whenever something above changed.
    pub rev: u32,
    /** The last answer that mentioned it. */ round: u32,
}
impl Default for Torrent {
    fn default() -> Self {
        let e: Text = "".into();
        Torrent { id: e.clone(), name: e.clone(), state: State::Stopped, error: e.clone(), progress: 0., ratio: 0., size: 0, left: 0, downloaded: 0, uploaded: 0, dl: 0, ul: 0, eta: -1, added: 0, finished: 0, activity: 0, seeds: 0, seeds_all: -1, peers: 0, peers_all: -1, queue: 0, dl_limit: 0, ul_limit: 0, category: e.clone(), tags: e.clone(), tracker: e.clone(), path: e, sequential: false, first_last: false, super_seed: false, forced: false, auto: false, private: false, number: 0, priority: 0, rev: 0, round: 0 }
    }
}
impl Torrent {
    pub fn complete(&self) -> bool { self.left == 0 && self.size > 0 }
    pub fn stopped(&self) -> bool { matches!(self.state, State::Stopped | State::Done) }
    pub fn has_tag(&self, t: &str) -> bool { self.tags.split(',').any(|x| x.trim() == t) }
}

/// The server as a whole.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub dl: u64, pub ul: u64, pub dl_limit: i64, pub ul_limit: i64, pub slow: bool, pub free: i64,
    pub session_dl: u64, pub session_ul: u64, pub ever_dl: u64, pub ever_ul: u64,
    pub dht: i64, pub connection: String, pub queueing: bool, pub version: String,
}

/// A short, fast hash. The keys come from the person's own server, so nobody is trying to make them collide.
#[derive(Default, Clone, Copy)]
pub struct Quick(u64);
impl std::hash::Hasher for Quick {
    fn write(&mut self, b: &[u8]) { for c in b.chunks(8) { let mut x = [0u8; 8]; x[..c.len()].copy_from_slice(c); self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(x)).wrapping_mul(0x517c_c1b7_2722_0a95) } }
    fn write_u8(&mut self, n: u8) { self.0 = (self.0.rotate_left(5) ^ n as u64).wrapping_mul(0x517c_c1b7_2722_0a95) }
    fn finish(&self) -> u64 { self.0 ^ self.0 >> 32 }
}
type Fast = std::hash::BuildHasherDefault<Quick>;

#[derive(Default)]
pub struct Store {
    pub torrents: Vec<Torrent>, at: HashMap<Text, usize, Fast>, texts: HashSet<Text, Fast>, round: u32,
    pub totals: Totals, pub categories: BTreeMap<String, String>, pub tags: Vec<String>,
    /// Rises on every change that a screen could show.
    pub rev: u32,
    /// Names of torrents that finished since the screen last asked.
    pub finished: Vec<Text>,
}
impl Store {
    pub fn get(&self, id: &str) -> Option<&Torrent> { self.at.get(id).map(|i| &self.torrents[*i]) }
    pub fn text(&mut self, s: &str) -> Text { if let Some(t) = self.texts.get(s) { return t.clone() } let t: Text = s.into(); self.texts.insert(t.clone()); t }
    /// Changes a torrent, making it first if it's new. `f` says whether anything changed.
    pub fn put(&mut self, id: &str, f: impl FnOnce(&mut Torrent, &mut dyn FnMut(&str) -> Text) -> bool) {
        let (i, new) = match self.at.get(id) { Some(i) => (*i, false), None => { let t: Text = id.into(); self.at.insert(t.clone(), self.torrents.len()); self.torrents.push(Torrent { id: t, ..Default::default() }); (self.torrents.len() - 1, true) } };
        let texts = &mut self.texts; let round = self.round; let t = &mut self.torrents[i]; t.round = round; let was = t.complete();
        let mut keep = |s: &str| -> Text { if let Some(t) = texts.get(s) { return t.clone() } let t: Text = s.into(); texts.insert(t.clone()); t };
        if f(t, &mut keep) || new {
            self.rev = self.rev.wrapping_add(1); t.rev = self.rev;
            if !new && !was && t.complete() { self.finished.push(t.name.clone()) }
        }
    }
    pub fn remove(&mut self, id: &str) {
        let Some(i) = self.at.remove(id) else { return };
        self.torrents.swap_remove(i); if let Some(t) = self.torrents.get(i) { self.at.insert(t.id.clone(), i); }
        self.rev = self.rev.wrapping_add(1);
    }
    /// Starts a new answer. After a full one, `drop_absent` removes what it left out.
    pub fn begin(&mut self) { self.round = self.round.wrapping_add(1) }
    pub fn drop_absent(&mut self) { let gone: Vec<Text> = self.torrents.iter().filter(|t| t.round != self.round).map(|t| t.id.clone()).collect(); for g in gone { self.remove(&g) } }
    pub fn set_totals(&mut self, t: Totals) { if t != self.totals { self.totals = t; self.rev = self.rev.wrapping_add(1) } }
    /// Drops shared texts nobody uses any more.
    pub fn tidy(&mut self) { self.texts.retain(|t| Arc::strong_count(t) > 1); }
}
/// Writes `v` into `at`, and says whether that made a difference.
pub fn set<T: PartialEq>(at: &mut T, v: T) -> bool { if *at == v { false } else { *at = v; true } }

/// Something to do to the chosen torrents.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Start, ForceStart(bool), Stop, Recheck, Announce, Delete { files: bool },
    QueueTop, QueueUp, QueueDown, QueueBottom,
    Location { path: String, relocate: bool }, Rename(String), Comment(String),
    Category(String), Tags(Vec<String>), /** More tags, or fewer, with commas between; the others stay. */ Tag(String, bool),
    /// Bytes a second; 0 is none.
    DownLimit(i64), UpLimit(i64),
    /// Ratio, then minutes seeded, then minutes idle. `None` follows the server's settings, below zero is no limit.
    Share { ratio: Option<f64>, time: Option<i64>, idle: Option<i64>, after: String },
    Sequential(bool), FirstLast(bool), SuperSeed(bool), Auto(bool),
    AddPeers(String), AddTrackers(String), RemoveTracker(String), EditTracker { from: String, to: String },
    AddSeed(String), RemoveSeed(String),
    FilePriority { files: Vec<usize>, to: Want }, RenamePath { from: String, to: String, folder: bool },
    Priority(i32), Group(String), PeerLimit(i64), HonourLimits(bool),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Want { Skip, Low, #[default] Normal, High, Max }
impl Want { pub fn label(self) -> &'static str { match self { Want::Skip => "Skip", Want::Low => "Low", Want::Normal => "Normal", Want::High => "High", Want::Max => "Maximum" } } }

#[derive(Clone, Debug, Default)]
pub struct Add {
    /// Links and magnets, one per line.
    pub links: String, pub files: Vec<(String, Vec<u8>)>,
    pub path: String, pub category: String, pub tags: Vec<String>, pub stopped: bool, pub top: bool, pub sequential: bool, pub first_last: bool,
    pub skip_check: bool, pub auto: Option<bool>, pub rename: String, pub layout: String, pub stop_when: String, pub cookies: String,
    pub dl_limit: i64, pub ul_limit: i64, pub priority: i32, pub peer_limit: i64, pub unwanted: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct File { pub index: usize, pub name: String, pub size: u64, pub progress: f32, pub want: Want }
#[derive(Clone, Debug, Default)]
pub struct Tracker { pub url: String, pub tier: i64, pub status: String, pub ok: bool, pub message: String, pub seeds: i64, pub leeches: i64, pub peers: i64, pub next: i64, pub number: i64, pub fixed: bool }
#[derive(Clone, Debug, Default)]
pub struct Peer { pub address: String, pub client: String, pub flags: String, pub country: String, pub progress: f32, pub dl: u64, pub ul: u64, pub downloaded: u64, pub uploaded: u64 }
/// What an answer to a direct API call holds.
#[derive(Clone, Debug)]
pub enum Reply { Text(String), File { name: String, data: Vec<u8> } }
