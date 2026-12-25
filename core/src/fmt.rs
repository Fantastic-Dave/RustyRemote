//! Numbers as people read them.
use std::sync::atomic::{AtomicI64, Ordering};
/// Seconds east of Greenwich, set by the app when it starts.
pub static ZONE: AtomicI64 = AtomicI64::new(0);

pub fn bytes(n: u64) -> String {
    const U: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let (mut x, mut i) = (n as f64, 0); while x >= 1000. && i < 5 { x /= 1024.; i += 1 }
    if i == 0 { format!("{n} B") } else if x >= 100. { format!("{x:.0} {}", U[i]) } else if x >= 10. { format!("{x:.1} {}", U[i]) } else { format!("{x:.2} {}", U[i]) }
}
pub fn speed(n: u64) -> String { if n == 0 { "0".into() } else { format!("{}/s", bytes(n)) } }
pub fn limit(n: i64) -> String { if n <= 0 { "No limit".into() } else { speed(n as u64) } }
pub fn span(s: i64) -> String {
    let (d, h, m) = (s / 86400, s / 3600 % 24, s / 60 % 60);
    if s < 0 { "∞".into() } else if d > 365 { format!("{}y {}d", d / 365, d % 365) } else if d > 0 { format!("{d}d {h}h") } else if h > 0 { format!("{h}h {m}m") } else if m > 0 { format!("{m}m {}s", s % 60) } else { format!("{s}s") }
}
pub fn percent(p: f32) -> String { if p >= 1. { "100%".into() } else { format!("{:.1}%", (p * 1000.).floor() / 10.) } }
pub fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) }
/// Year, month, day, hour, minute, second in local time.
fn parts(t: i64) -> (i64, i64, i64, i64, i64, i64) {
    let t = t + ZONE.load(Ordering::Relaxed); let (z, s) = (t.div_euclid(86400) + 719468, t.rem_euclid(86400));
    let era = z.div_euclid(146097); let doe = z.rem_euclid(146097); let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1, s / 3600, s / 60 % 60, s % 60)
}
pub fn date(t: i64) -> String {
    if t <= 0 { return "Never".into() } let (y, m, d, h, mi, _) = parts(t);
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{d} {} {y}, {h:02}:{mi:02}", M[(m - 1) as usize])
}
pub fn clock(t: i64) -> String { let (_, m, d, h, mi, s) = parts(t); format!("{d:02}/{m:02} {h:02}:{mi:02}:{s:02}") }
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn reads_well() {
        assert_eq!(bytes(999), "999 B"); assert_eq!(bytes(1024), "1.00 KiB"); assert_eq!(bytes(1000), "0.98 KiB"); assert_eq!(bytes(5 << 30), "5.00 GiB"); assert_eq!(bytes(1000 << 20), "0.98 GiB");
        assert_eq!(span(59), "59s"); assert_eq!(span(3 * 86400 + 7200), "3d 2h"); assert_eq!(span(-1), "∞");
        assert_eq!(percent(0.99999), "99.9%"); assert_eq!(percent(1.), "100%"); assert_eq!(date(1766649600), "25 Dec 2025, 08:00"); assert_eq!(date(951782400), "29 Feb 2000, 00:00");
    }
}
