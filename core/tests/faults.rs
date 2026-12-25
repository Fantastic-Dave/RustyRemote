//! What the client makes of a bad network. A tiny pretend qBittorrent misbehaves in every way, and has to be forgiven afterwards.
use rustyremote_core::{Client, config::Profile, http::{self, Error}};
use std::{io::{Read, Write}, net::TcpListener, sync::{Arc, Mutex}, thread, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq)]
enum Mood { Fine, Slow(u64), Silent, Cut, Slam, Rubbish, Forgetful }
fn server() -> (u16, Arc<Mutex<Mood>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap(); let port = l.local_addr().unwrap().port(); let mood = Arc::new(Mutex::new(Mood::Fine)); let m = mood.clone();
    thread::spawn(move || for s in l.incoming().flatten() { let m = m.clone(); thread::spawn(move || {
        let mut s = s; let mut b = vec![0; 8192];
        loop {
            let n = s.read(&mut b).unwrap_or(0); if n == 0 { return } let q = String::from_utf8_lossy(&b[..n]).into_owned(); let mut now = *m.lock().unwrap();
            // Signed out in the meantime: one refusal, then all is well.
            if now == Mood::Forgetful && q.contains("maindata") { *m.lock().unwrap() = Mood::Fine; let _ = s.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n"); continue } if now == Mood::Forgetful { now = Mood::Fine }
            let t = if q.contains("webapiVersion") { "2.11.4".into() } else if q.contains("app/version") { "v5.1.0".into() } else if q.contains("rid=0") { r#"{"rid":1,"full_update":true,"torrents":{"aa":{"name":"One","dlspeed":1}},"server_state":{"dl_info_speed":1}}"#.to_string() } else { r#"{"rid":2,"torrents":{"aa":{"dlspeed":2}}}"#.to_string() };
            let r = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{t}", t.len());
            match now { Mood::Slam => return, Mood::Silent => { while *m.lock().unwrap() == Mood::Silent { thread::sleep(Duration::from_millis(50)) } return } Mood::Cut => { let _ = s.write_all(&r.as_bytes()[..r.len() - 8]); return } Mood::Rubbish => { let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\n<html>"); } Mood::Slow(ms) => { thread::sleep(Duration::from_millis(ms)); let _ = s.write_all(r.as_bytes()); } _ => { let _ = s.write_all(r.as_bytes()); } }
        }
    }); });
    (port, mood)
}
fn speed(c: &Client) -> u64 { c.store.lock().unwrap().get("aa").map_or(0, |t| t.dl) }

#[test] fn recovers_from_everything() {
    let (port, mood) = server(); let set = |m| *mood.lock().unwrap() = m; let c = Client::new(&Profile { host: "127.0.0.1".into(), port, ..Default::default() }); c.poll().unwrap(); assert_eq!(speed(&c), 1);
    for m in [Mood::Slam, Mood::Cut] { set(m); let e = c.poll().unwrap_err(); assert!(matches!(e, Error::Offline(_)), "{e:?}"); assert_eq!(c.store.lock().unwrap().torrents.len(), 1, "what was known stays"); set(Mood::Fine); c.poll().unwrap(); assert_eq!(speed(&c), 2); }
    set(Mood::Rubbish); assert!(c.poll().is_err()); set(Mood::Fine); c.poll().unwrap(); set(Mood::Slow(1500)); let t = Instant::now(); c.poll().unwrap(); assert!(t.elapsed() >= Duration::from_millis(1400));
    set(Mood::Forgetful); c.poll().unwrap(); set(Mood::Fine); c.poll().unwrap(); assert_eq!(c.store.lock().unwrap().torrents.len(), 1);
}
#[test] fn gives_up_on_silence_and_says_so() {
    let (port, mood) = server(); let c = Client::new(&Profile { host: "127.0.0.1".into(), port, ..Default::default() }); c.poll().unwrap(); *mood.lock().unwrap() = Mood::Silent;
    http::patience(2); let t = Instant::now(); let e = c.q().unwrap().get("sync/maindata", &[("rid", "1")]).unwrap_err(); assert!(matches!(e, Error::Late(_)), "{e:?}"); assert!(t.elapsed() < Duration::from_secs(5)); *mood.lock().unwrap() = Mood::Fine; c.poll().unwrap();
}
#[test] fn a_silent_server_never_holds_up_another() {
    let ((bad, mood), (good, _)) = (server(), server()); let a = Client::new(&Profile { host: "127.0.0.1".into(), port: bad, ..Default::default() }); a.poll().unwrap(); *mood.lock().unwrap() = Mood::Silent; let h = thread::spawn(move || { let _ = a.poll(); });
    let b = Client::new(&Profile { host: "127.0.0.1".into(), port: good, ..Default::default() }); let t = Instant::now(); b.poll().unwrap(); assert!(t.elapsed() < Duration::from_secs(1)); *mood.lock().unwrap() = Mood::Fine; h.join().unwrap();
}
