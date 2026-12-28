//! Windows and Linux: the window, one copy at a time, files, links and updates.
use rustyremote_core::fmt;
use slint::{ComponentHandle, winit_030::{EventResult, WinitWindowAccessor, winit}};
use std::{cell::RefCell, io::{Read, Write}, net::{TcpListener, TcpStream}, path::{Path, PathBuf}, sync::Mutex, time::Duration};
const NAME: &str = "RustyRemote";
/// A mouse and a keyboard: click to choose, click twice to open, and menus at the pointer.
pub const MOUSE: bool = true;

fn soon(f: impl FnOnce() + Send + 'static) { let _ = slint::invoke_from_event_loop(f); }
fn say(t: impl Into<String>) { let t = t.into(); soon(move || if let Some(u) = crate::ui::ui() { u.say(t) }) }
pub fn copy(t: &str) {
    // On Linux whoever copied something has to stay around to hand it over, so the clipboard is kept.
    static BOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
    let mut b = BOARD.lock().unwrap(); if b.is_none() { *b = arboard::Clipboard::new().ok() } if let Some(b) = b.as_mut() { let _ = b.set_text(t); }
}
/// There's nowhere to share to on a computer, so magnet links open whatever is set up for them.
pub fn share(t: &str) { open_url(t) }
pub fn open_url(u: &str) { if !["http://", "https://", "magnet:"].iter().any(|p| u.starts_with(p)) { return } let u = u.to_string(); std::thread::spawn(move || if open::that_detached(&u).is_err() { say("Nothing on this computer opens that.") }); }
pub fn pick(many: bool) {
    let d = rfd::FileDialog::new().set_title(if many { "Choose .torrent files" } else { "Choose a file" }); let d = if many { d.add_filter("Torrents", &["torrent"]).add_filter("All files", &["*"]) } else { d };
    std::thread::spawn(move || { let v = if many { d.pick_files().unwrap_or_default() } else { d.pick_file().into_iter().collect() }; soon(move || crate::ui::picked(v)) });
}
/// Puts a file in Downloads, never over another, and says where that is.
pub fn keep(name: &str, data: &[u8]) -> Result<String, String> { let dir = dirs::download_dir().or_else(dirs::home_dir).ok_or("there's no Downloads folder")?; std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?; std::fs::write(free_name(&dir, name), data).map_err(|e| e.to_string())?; Ok(dir.display().to_string()) }
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let name: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect(); let name = name.trim_end_matches(['.', ' ']); let (a, b) = name.rsplit_once('.').map_or((name, String::new()), |(a, b)| (a, format!(".{b}")));
    std::iter::once(name.to_string()).chain((2..).map(|n| format!("{a} ({n}){b}"))).map(|n| dir.join(n)).find(|p| !p.exists()).unwrap()
}
/// Returns memory that isn't needed any more to the system.
pub fn give_back() { #[cfg(all(target_os = "linux", target_env = "gnu"))] unsafe { libc::malloc_trim(0); } #[cfg(windows)] unsafe { use windows_sys::Win32::System::Memory::*; HeapCompact(GetProcessHeap(), 0); } }
pub fn scratch() -> PathBuf { std::env::temp_dir().join("RustyRemote-update") }

// ---- Updates ----
fn me() -> PathBuf { std::env::current_exe().unwrap_or_default() }
fn installed() -> bool { cfg!(windows) && me().with_file_name("Uninstall.exe").exists() }
fn packaged() -> bool { cfg!(target_os = "linux") && me().starts_with("/usr/bin") && Path::new("/usr/bin/dpkg").exists() }
/// The end of the name of the file that updates this copy.
pub fn package() -> String {
    let win = match std::env::consts::ARCH { "x86_64" => "x64", "aarch64" => "arm64", _ => "x86" }; let deb = match std::env::consts::ARCH { "x86_64" => "amd64", "aarch64" => "arm64", _ => "armhf" };
    if cfg!(windows) { format!("-windows-{win}-{}.exe", if installed() { "setup" } else { "portable" }) } else if packaged() { format!("-linux-{deb}.deb") } else { format!("-linux-{}.tar.gz", match std::env::consts::ARCH { "arm" => "armv7", a => a }) }
}
fn again() { let _ = std::process::Command::new(me_after()).env("RUSTYREMOTE_WAIT", "1").spawn(); let _ = slint::quit_event_loop(); }
/// On Linux a replaced program's own path gets " (deleted)" added.
fn me_after() -> PathBuf { static AT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new(); AT.get_or_init(me).clone() }
pub fn install(f: &Path) {
    let f = f.to_path_buf(); let here = me_after(); let bad = |e: String| soon(move || crate::ui::install_failed(e));
    if installed() { match std::process::Command::new(&f).args(["/S", "/RELAUNCH"]).spawn() { Ok(_) => { let _ = slint::quit_event_loop(); } Err(e) => bad(e.to_string()) } return }
    std::thread::spawn(move || {
        if packaged() { return match std::process::Command::new("pkexec").args(["apt-get", "install", "-y", "--allow-downgrades"]).arg(&f).status() { Ok(s) if s.success() => soon(again), Ok(_) => bad(String::new()), Err(_) => { let _ = std::fs::read(&f).map(|d| keep(&f.file_name().unwrap().to_string_lossy(), &d)); bad("open the .deb file in your Downloads folder instead".into()) } } }
        let new = here.with_extension("new"); let old = here.with_extension("old");
        let r = (|| -> std::io::Result<()> { if cfg!(windows) { std::fs::copy(&f, &new)?; } else { unpack(&f, &new)?; } let _ = std::fs::remove_file(&old); std::fs::rename(&here, &old)?; std::fs::rename(&new, &here).inspect_err(|_| { let _ = std::fs::rename(&old, &here); })?; if !cfg!(windows) { let _ = std::fs::remove_file(&old); } let _ = std::fs::remove_file(&f); Ok(()) })();
        match r { Ok(()) => soon(again), Err(e) => { let _ = std::fs::remove_file(&new); let _ = std::fs::read(&f).map(|d| keep(&f.file_name().unwrap().to_string_lossy(), &d)); bad(format!("{e}. The new version is in your Downloads folder")) } }
    });
}
/// Takes the program, and nothing else, out of the archive.
fn unpack(f: &Path, to: &Path) -> std::io::Result<()> {
    let mut a = tar::Archive::new(flate2::read::GzDecoder::new(std::fs::File::open(f)?));
    for e in a.entries()? { let mut e = e?; if e.path()?.file_name().is_some_and(|n| n == "rustyremote") && e.header().entry_type().is_file() { let mut o = std::fs::File::create(to)?; std::io::copy(&mut e, &mut o)?; o.sync_all()?; #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(to, std::fs::Permissions::from_mode(0o755))?; } return Ok(()) } }
    Err(std::io::Error::other("the archive doesn't hold the program"))
}

// ---- One copy at a time ----
/// Holds the lock while the app runs. A second copy hands over what it was asked to open and leaves.
fn only_one(data: &Path, ask: &[String]) -> Option<std::fs::File> {
    let _ = std::fs::create_dir_all(data); let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(data.join("running.lock")).ok()?; let door = data.join("door");
    if std::env::var_os("RUSTYREMOTE_WAIT").is_some() { for _ in 0..100 { if f.try_lock().is_ok() { break } std::thread::sleep(Duration::from_millis(100)) } let _ = f.unlock(); }
    if f.try_lock().is_err() {
        for _ in 0..20 { if let Some((port, word)) = std::fs::read_to_string(&door).ok().and_then(|t| t.split_once(' ').and_then(|(p, w)| Some((p.parse::<u16>().ok()?, w.to_string())))) && let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) { let _ = write!(s, "{word}\n{}", ask.join("\n")); return None } std::thread::sleep(Duration::from_millis(100)) } return None;
    }
    if let Ok(l) = TcpListener::bind("127.0.0.1:0") && let Ok(a) = l.local_addr() {
        let mut r = std::collections::hash_map::RandomState::new(); let word: String = (0..4).map(|_| { use std::hash::BuildHasher; let n = r.hash_one(std::time::Instant::now()); r = std::collections::hash_map::RandomState::new(); format!("{n:016x}") }).collect();
        let _ = std::fs::remove_file(&door); let mut o = std::fs::OpenOptions::new(); o.write(true).create(true).truncate(true); #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); } if let Ok(mut d) = o.open(&door) { let _ = write!(d, "{} {word}", a.port()); }
        // Only another copy run by the same person can have read the word.
        let _ = std::thread::Builder::new().stack_size(128 << 10).spawn(move || for s in l.incoming().flatten() { let _ = s.set_read_timeout(Some(Duration::from_secs(2))); let mut t = String::new(); let _ = s.take(64 << 10).read_to_string(&mut t); if let Some((w, ask)) = t.split_once('\n') && w == word { let ask: Vec<String> = ask.lines().map(String::from).collect(); soon(move || { raise(); for a in ask { crate::ui::arrived(a) } }) } });
    }
    Some(f)
}
thread_local!(static WIN: RefCell<Option<slint::Weak<crate::Main>>> = const { RefCell::new(None) });
fn raise() { WIN.with(|w| if let Some(m) = w.borrow().as_ref().and_then(|w| w.upgrade()) { m.window().set_minimized(false); m.window().with_winit_window(|w| w.focus_window()); }); }

#[cfg(unix)]
fn zone() -> i64 { // SAFETY: localtime_r only writes to the struct it's given.
    unsafe { let t = libc::time(std::ptr::null_mut()); let mut l: libc::tm = std::mem::zeroed(); if libc::localtime_r(&t, &mut l).is_null() { 0 } else { l.tm_gmtoff as i64 } } }
#[cfg(windows)]
fn zone() -> i64 { use windows_sys::Win32::System::Time::*; // SAFETY: the struct is plain numbers and belongs to this call.
    unsafe { let mut z: TIME_ZONE_INFORMATION = std::mem::zeroed(); let r = GetTimeZoneInformation(&mut z); -((z.Bias + if r == 2 { z.DaylightBias } else { z.StandardBias }) as i64) * 60 } }

fn key(k: &winit::keyboard::Key, ctrl: bool) -> bool {
    use winit::keyboard::{Key, NamedKey}; let Some(u) = crate::ui::ui() else { return false };
    match k {
        Key::Named(NamedKey::Escape) => { crate::ui::back(); true } Key::Named(NamedKey::F5) => { if let Some(c) = u.client() { c.afresh() } u.poke(); true }
        Key::Character(c) if ctrl => match c.to_lowercase().as_str() { "n" | "o" => { u.act("add"); true } "," => { u.act("tools"); true } "l" => { u.act("slow"); true } d if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() && d != "0" => { let id = u.set.borrow().profiles.get(d.parse::<usize>().unwrap() - 1).map(|p| p.id); if let Some(id) = id { u.switch(id) } true } _ => false },
        _ => false,
    }
}

pub fn main() {
    // glibc keeps memory per thread; two pools are plenty here.
    #[cfg(all(target_os = "linux", target_env = "gnu"))] unsafe { libc::mallopt(libc::M_ARENA_MAX, 2); libc::mallopt(libc::M_TRIM_THRESHOLD, 256 << 10); }
    let _ = me_after(); let _ = std::fs::remove_file(me_after().with_extension("old"));
    let ask: Vec<String> = std::env::args().skip(1).map(|a| if a.contains(':') && !Path::new(&a).exists() { a.strip_prefix("file://").map(String::from).unwrap_or(a) } else { std::path::absolute(&a).map(|p| p.display().to_string()).unwrap_or(a) }).collect();
    let data = std::env::var_os("RUSTYREMOTE_HOME").map(PathBuf::from).or_else(|| dirs::data_local_dir().map(|d| d.join(NAME))).unwrap_or_else(|| NAME.into());
    let Some(_lock) = only_one(&data, &ask) else { return }; fmt::ZONE.store(zone(), std::sync::atomic::Ordering::Relaxed);
    let crash = data.join("crash.txt"); std::panic::set_hook(Box::new(move |i| { let t = format!("Rusty Remote {} on {} {}\n{i}\n{}\n", crate::VERSION, std::env::consts::OS, std::env::consts::ARCH, std::thread::current().name().unwrap_or("?")); let _ = std::fs::write(&crash, &t); eprintln!("{t}"); }));
    // Drawn without the graphics card: a window full of text doesn't need one, and drivers cost far more memory than this app.
    if std::env::var_os("SLINT_BACKEND").is_none() { let _ = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select(); }
    let win = crate::ui::open(data); WIN.with(|x| *x.borrow_mut() = Some(win.as_weak()));
    let (w, h) = crate::ui::ui().map(|u| { let s = u.set.borrow(); (s.width, s.height) }).unwrap(); win.window().set_size(slint::LogicalSize::new(w.clamp(340., 4000.), h.clamp(400., 3000.)));
    let mut ctrl = false; let (mut hidden, mut small) = (false, false);
    win.window().on_winit_window_event(move |w, e| {
        use winit::event::{ElementState, MouseButton, WindowEvent as E}; let was = hidden || small;
        match e {
            E::ModifiersChanged(m) => ctrl = m.state().control_key(), E::Focused(true) => fmt::ZONE.store(zone(), std::sync::atomic::Ordering::Relaxed), E::Occluded(o) => hidden = *o, E::Resized(s) => small = s.width == 0 || w.with_winit_window(|w| w.is_minimized() == Some(true)).unwrap_or(false),
            E::KeyboardInput { event, is_synthetic: false, .. } if event.state == ElementState::Pressed => if key(&event.logical_key, ctrl) { return EventResult::PreventDefault }, E::MouseInput { state: ElementState::Pressed, button: MouseButton::Back, .. } => { crate::ui::back(); return EventResult::PreventDefault }
            E::DroppedFile(p) => { let p = p.display().to_string(); soon(move || crate::ui::arrived(p)); return EventResult::PreventDefault } _ => (),
        }
        if was != (hidden || small) { crate::ui::set_visible(was) } EventResult::Propagate
    });
    if !ask.is_empty() { let t = slint::Timer::default(); t.start(slint::TimerMode::SingleShot, Duration::from_millis(300), move || for a in &ask { crate::ui::arrived(a.clone()) }); std::mem::forget(t) }
    let _ = win.run(); let s = win.window().size().to_logical(win.window().scale_factor());
    if let Some(u) = crate::ui::ui() && !win.window().is_maximized() && s.width > 300. { let mut x = u.set.borrow_mut(); x.width = s.width; x.height = s.height } crate::ui::close(); std::process::exit(0)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn never_over_another_file() { let d = std::env::temp_dir().join(format!("rr-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let put = |n: &str| std::fs::write(d.join(n), b"x").unwrap(); assert_eq!(free_name(&d, "a.zip"), d.join("a.zip")); put("a.zip"); put("a (2).zip"); assert_eq!(free_name(&d, "a.zip"), d.join("a (3).zip")); assert_eq!(free_name(&d, "../x:y "), d.join("..-x-y")); let _ = std::fs::remove_dir_all(d); }
    #[test] fn takes_only_the_program() {
        let d = std::env::temp_dir().join(format!("rr-tar-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let at = d.join("a.tar.gz");
        let mut t = tar::Builder::new(flate2::write::GzEncoder::new(std::fs::File::create(&at).unwrap(), flate2::Compression::fast())); for (n, b) in [("RustyRemote-1/install.sh", "no"), ("RustyRemote-1/rustyremote", "yes")] { let mut h = tar::Header::new_gnu(); h.set_size(b.len() as u64); h.set_mode(0o644); t.append_data(&mut h, n, b.as_bytes()).unwrap(); } t.into_inner().unwrap().finish().unwrap();
        unpack(&at, &d.join("out")).unwrap(); assert_eq!(std::fs::read(d.join("out")).unwrap(), b"yes"); std::fs::write(&at, b"junk").unwrap(); assert!(unpack(&at, &d.join("out2")).is_err()); let _ = std::fs::remove_dir_all(d);
    }
}
