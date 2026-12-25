//! Updates from GitHub releases. Nothing here runs by itself unless that's turned on in Settings.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{io::{Read, Write}, path::Path, sync::atomic::{AtomicU32, Ordering}};

pub const REPO: &str = "Fantastic-Dave/RustyRemote";
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Update { pub version: String, pub notes: String, pub untested: bool, pub name: String, pub url: String, pub size: u64, pub sha256: String }

fn number(v: &str) -> Vec<u32> { v.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next().unwrap_or("").split('.').map(|x| x.parse().unwrap_or(0)).chain([0, 0, 0]).take(3).collect() }
pub fn newer(a: &str, than: &str) -> bool { number(a) > number(than) }

/// The newest release that has the file `ending` names, if it's newer than `have`.
pub fn check(have: &str, ending: &str, untested: bool) -> Result<Option<Update>, String> {
    let mut r = crate::http::agent(false, 30, true).get(format!("https://api.github.com/repos/{REPO}/releases?per_page=20")).header("Accept", "application/vnd.github+json").call().map_err(|_| "GitHub can't be reached right now.".to_string())?;
    match r.status().as_u16() { 200 => (), 404 => return Ok(None), 403 | 429 => return Err("GitHub is limiting requests. Try again in an hour.".into()), c => return Err(format!("GitHub answered with error {c}.")) }
    let v: Value = serde_json::from_str(&r.body_mut().with_config().limit(8 << 20).read_to_string().map_err(|e| e.to_string())?).map_err(|_| "GitHub's answer couldn't be read.".to_string())?;
    Ok(pick(&v, have, ending, untested))
}
pub fn pick(v: &Value, have: &str, ending: &str, untested: bool) -> Option<Update> {
    v.as_array()?.iter().filter_map(|r| {
        if r["draft"] == true || (r["prerelease"] == true && !untested) { return None }
        let a = r["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(ending)))?; let url = a["browser_download_url"].as_str()?;
        if !url.starts_with(&format!("https://github.com/{REPO}/releases/download/")) { return None }
        // Without a checksum there's no telling whether the file arrived whole.
        let sha256 = a["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
        Some(Update { version: r["tag_name"].as_str()?.trim_start_matches('v').into(), notes: r["body"].as_str().unwrap_or("").replace('\r', "").trim().into(), untested: r["prerelease"] == true, name: a["name"].as_str()?.into(), url: url.into(), size: a["size"].as_u64()?, sha256 })
    }).filter(|u| newer(&u.version, have)).max_by_key(|u| number(&u.version))
}
/// Saves the update to `to`, and only leaves it there if it is exactly what GitHub says it published.
pub fn fetch(u: &Update, to: &Path, percent: &AtomicU32) -> Result<(), String> { let r = get(u, to, percent); if r.is_err() { let _ = std::fs::remove_file(to); } r }
fn get(u: &Update, to: &Path, percent: &AtomicU32) -> Result<(), String> {
    let disk = |e: std::io::Error| format!("The update couldn't be saved ({e}).");
    let mut r = crate::http::agent(false, 1800, true).get(&u.url).call().map_err(|_| "GitHub can't be reached right now.".to_string())?;
    if r.status().as_u16() != 200 { return Err(format!("GitHub answered with error {}.", r.status().as_u16())) }
    let mut f = std::fs::File::create(to).map_err(disk)?; let (mut h, mut at, mut b) = (Sha256::new(), 0u64, vec![0u8; 64 << 10]); let mut body = r.body_mut().as_reader();
    loop {
        let n = body.read(&mut b).map_err(|_| "The download stopped. Try again when the connection is better.".to_string())?; if n == 0 { break }
        at += n as u64; if at > u.size { break }
        h.update(&b[..n]); f.write_all(&b[..n]).map_err(disk)?; percent.store((at * 100 / u.size.max(1)) as u32, Ordering::Relaxed);
    }
    f.sync_all().map_err(disk)?; let got: String = h.finalize().iter().map(|x| format!("{x:02x}")).collect();
    if at != u.size || got != u.sha256 { return Err("The download didn't match what was published, so it was thrown away.".into()) }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*; use serde_json::json;
    fn rel(tag: &str, pre: bool, url: &str) -> Value { json!({"tag_name": tag, "prerelease": pre, "draft": false, "body": "x", "assets": [{"name": "RustyRemote-arm64.apk", "size": 5, "browser_download_url": url, "digest": "sha256:AB"}]}) }
    #[test] fn versions() { assert!(newer("v0.3.1", "0.3.0") && newer("0.10.0", "0.9.9") && !newer("0.3.0", "0.3.0") && !newer("rubbish", "0.0.0")); }
    #[test] fn only_our_newest() {
        let ok = |t: &str| format!("https://github.com/{REPO}/releases/download/{t}/a.apk");
        let v = json!([rel("v0.2.0", false, &ok("v0.2.0")), rel("v0.4.0", true, &ok("v0.4.0")), rel("v0.9.0", false, "https://example.com/a.apk")]);
        assert_eq!(pick(&v, "0.1.0", "arm64.apk", true).unwrap().version, "0.4.0"); assert_eq!(pick(&v, "0.1.0", "arm64.apk", false).unwrap().version, "0.2.0"); assert!(pick(&v, "0.4.0", "arm64.apk", true).is_none() && pick(&v, "0.1.0", ".exe", true).is_none());
        let mut bare = rel("v1.0.0", false, &ok("v1.0.0")); bare["assets"][0]["digest"] = Value::Null; assert!(pick(&json!([bare]), "0.1.0", ".apk", true).is_none());
    }
}
