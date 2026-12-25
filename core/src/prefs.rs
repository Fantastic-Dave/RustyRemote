//! Names, order and kinds for the settings of both servers. A setting that isn't listed still shows, under "Everything else".
use crate::model::Kind;
use serde_json::{Map, Value};
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How { Plain, Lines, Secret, /** Kept in bytes a second, shown in KiB/s. */ Rate, /** Minutes after midnight. */ Clock, List, Json, Fixed, Interface, Choice(&'static str) }
#[derive(Clone, Debug)]
pub struct Field { pub key: String, pub group: &'static str, pub label: String, pub unit: &'static str, pub how: How }
impl Field {
    pub fn choices(&self) -> Vec<(&'static str, &'static str)> { if let How::Choice(c) = self.how { c.split('/').filter_map(|x| x.split_once(':')).collect() } else { vec![] } }
    /// How a value looks in a box.
    pub fn show(&self, v: &Value) -> String {
        match (self.how, v) {
            (How::Rate, v) => (v.as_i64().unwrap_or(0).max(0) / 1024).to_string(), (How::Clock, v) => { let n = v.as_i64().unwrap_or(0); format!("{:02}:{:02}", n / 60, n % 60) }
            (How::List, Value::Array(a)) => a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", "), (_, Value::String(s)) => s.clone(), (_, Value::Null) => String::new(), (_, v @ (Value::Object(_) | Value::Array(_))) => serde_json::to_string(v).unwrap_or_default(), (_, v) => v.to_string(),
        }
    }
    /// What was typed, as the server wants it. `was` is the value it replaces.
    pub fn read(&self, t: &str, was: &Value) -> Result<Value, String> {
        let bad = |w: &str| format!("“{}” should be {w}.", self.label); let t = t.trim_end_matches(['\n', '\r']);
        Ok(match self.how {
            How::Rate => (t.trim().parse::<i64>().map_err(|_| bad("a whole number"))?.max(0) * 1024).into(),
            How::Clock => { let (h, m) = t.trim().split_once(':').ok_or_else(|| bad("a time like 21:30"))?; let (h, m): (i64, i64) = (h.parse().map_err(|_| bad("a time like 21:30"))?, m.parse().map_err(|_| bad("a time like 21:30"))?); if !(0..24).contains(&h) || !(0..60).contains(&m) { return Err(bad("a time like 21:30")) } (h * 60 + m).into() }
            How::List => t.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()).map(Value::from).collect(), How::Json => serde_json::from_str(t).map_err(|_| bad("valid JSON"))?,
            _ => match was {
                Value::Bool(_) => (t == "true").into(), Value::Number(n) if n.is_f64() => t.trim().replace(',', ".").parse::<f64>().map_err(|_| bad("a number"))?.into(),
                Value::Number(_) => { let x = t.trim().replace(',', "."); if let Ok(n) = x.parse::<i64>() { n.into() } else { x.parse::<f64>().map_err(|_| bad("a number"))?.into() } }
                Value::Object(_) | Value::Array(_) => serde_json::from_str(t).map_err(|_| bad("valid JSON"))?, _ => t.into(),
            },
        })
    }
}
fn known(k: Kind) -> Vec<Field> {
    let t = match k { Kind::Qbittorrent => include_str!("qbittorrent.prefs"), Kind::Transmission => include_str!("transmission.prefs") }; let mut group = "";
    t.lines().filter_map(|l| {
        if let Some(g) = l.strip_prefix('[') { group = g.trim_end_matches(']'); return None } let mut p = l.splitn(3, '|'); let (key, label, x) = (p.next()?, p.next()?, p.next().unwrap_or(""));
        let how = match x { "lines" => How::Lines, "secret" => How::Secret, "rate" => How::Rate, "clock" => How::Clock, "list" => How::List, "json" => How::Json, "fixed" => How::Fixed, "iface" => How::Interface, x if x.starts_with('=') => How::Choice(&x[1..]), _ => How::Plain };
        Some(Field { key: key.into(), group, label: label.into(), unit: if how == How::Rate { "KiB/s, 0 for no limit" } else { x.strip_prefix("u:").unwrap_or("") }, how })
    }).collect()
}
/// "send_buffer_size" becomes "Send buffer size".
fn plain(k: &str) -> String { let t = k.replace('_', " "); let mut c = t.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }
/// The fields this server has, in order. Passwords can be set but never come back, so those are always there.
pub fn fields(k: Kind, have: &Map<String, Value>) -> Vec<Field> {
    let mut o: Vec<Field> = known(k); let listed: Vec<String> = o.iter().map(|f| f.key.clone()).collect();
    o.retain(|f| have.contains_key(&f.key) || (f.how == How::Secret && have.keys().any(|h| h.rsplit_once('_').map(|x| x.0) == f.key.rsplit_once('_').map(|x| x.0))));
    for (key, v) in have { if !listed.contains(key) { o.push(Field { key: key.clone(), group: if k == Kind::Qbittorrent { "Advanced" } else { "Everything else" }, label: plain(key), unit: "", how: if v.is_object() || v.is_array() { How::Json } else { How::Plain } }) } }
    // Extra ones joined the end; bring each group together, in the order groups first appear.
    let mut order: Vec<&str> = vec![]; for f in &o { if !order.contains(&f.group) { order.push(f.group) } } o.sort_by_key(|f| order.iter().position(|g| *g == f.group)); o
}
#[cfg(test)]
mod tests {
    use super::*; use serde_json::json;
    #[test] fn shows_and_reads() {
        let m = json!({"dl_limit": 2048000, "scheduler_days": 1, "web_ui_username": "x", "max_ratio": 1.5, "new_thing_x": true, "async_io_threads": 10}); let f = fields(Kind::Qbittorrent, m.as_object().unwrap());
        let g = |k: &str| f.iter().find(|x| x.key == k).unwrap(); assert_eq!(g("dl_limit").show(&m["dl_limit"]), "2000"); assert_eq!(g("dl_limit").read("10", &m["dl_limit"]).unwrap(), 10240); assert!(g("dl_limit").read("x", &json!(1)).is_err());
        assert_eq!(g("scheduler_days").choices()[1], ("1", "Weekdays")); assert_eq!(g("scheduler_days").read("2", &json!(1)).unwrap(), 2); assert_eq!(g("max_ratio").read("2,5", &json!(1.5)).unwrap(), 2.5); assert_eq!(g("new_thing_x").label, "New thing x"); assert!(f.iter().any(|x| x.key == "web_ui_password") && !f.iter().any(|x| x.key == "proxy_password"));
        let t = fields(Kind::Transmission, json!({"alt_speed_time_begin": 540}).as_object().unwrap()); assert_eq!(t[0].show(&json!(540)), "09:00"); assert_eq!(t[0].read("21:30", &json!(540)).unwrap(), 1290); assert!(t[0].read("25:00", &json!(0)).is_err());
    }
}
