//! Just enough of the .torrent format to show what's inside before adding it.
use sha1::Digest;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta { pub name: String, pub hash: String, pub files: Vec<(String, u64)>, pub private: bool }
enum B<'a> { Int(i64), Str(&'a [u8]), List(Vec<B<'a>>), Dict(Vec<(&'a [u8], B<'a>, (usize, usize))>) }
impl<'a> B<'a> {
    fn get(&self, k: &str) -> Option<&B<'a>> { if let B::Dict(d) = self { d.iter().find(|x| x.0 == k.as_bytes()).map(|x| &x.1) } else { None } }
    fn int(&self) -> Option<i64> { if let B::Int(i) = self { Some(*i) } else { None } }
    fn text(&self) -> Option<String> { if let B::Str(s) = self { Some(String::from_utf8_lossy(s).into_owned()) } else { None } }
}
fn read<'a>(d: &'a [u8], at: &mut usize, deep: u32) -> Option<B<'a>> {
    if deep > 64 { return None }
    match *d.get(*at)? {
        b'i' => { let e = *at + d[*at..].iter().position(|c| *c == b'e')?; let n = std::str::from_utf8(&d[*at + 1..e]).ok()?.parse().ok()?; *at = e + 1; Some(B::Int(n)) }
        b'l' => { *at += 1; let mut v = vec![]; while *d.get(*at)? != b'e' { v.push(read(d, at, deep + 1)?) } *at += 1; Some(B::List(v)) }
        b'd' => { *at += 1; let mut v = vec![]; while *d.get(*at)? != b'e' { let B::Str(k) = read(d, at, deep + 1)? else { return None }; let s = *at; let x = read(d, at, deep + 1)?; v.push((k, x, (s, *at))) } *at += 1; Some(B::Dict(v)) }
        b'0'..=b'9' => { let c = *at + d[*at..].iter().position(|c| *c == b':')?; let n: usize = std::str::from_utf8(&d[*at..c]).ok()?.parse().ok()?; let e = (c + 1).checked_add(n)?; let s = d.get(c + 1..e)?; *at = e; Some(B::Str(s)) }
        _ => None,
    }
}
pub fn parse(d: &[u8]) -> Option<Meta> {
    let top = read(d, &mut 0, 0)?; let B::Dict(v) = &top else { return None };
    let (_, info, (a, b)) = v.iter().find(|x| x.0 == b"info")?; let t = |x: &B, k: &str| x.get(&format!("{k}.utf-8")).or(x.get(k)).and_then(|x| x.text());
    let name = t(info, "name")?; let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let mut files = vec![];
    let hash = if info.get("pieces").is_some() {
        if let Some(B::List(l)) = info.get("files") {
            for f in l { let p = f.get("path.utf-8").or(f.get("path")); let Some(B::List(p)) = p else { return None }; files.push((std::iter::once(name.clone()).chain(p.iter().filter_map(|x| x.text())).collect::<Vec<_>>().join("/"), f.get("length")?.int()?.max(0) as u64)) }
        } else { files.push((name.clone(), info.get("length")?.int()?.max(0) as u64)) }
        hex(&sha1::Sha1::digest(&d[*a..*b]))
    } else { walk(info.get("file tree")?, &name, &mut files); if files.len() == 1 && files[0].0 == format!("{name}/{name}") { files[0].0 = name.clone() } hex(&sha2::Sha256::digest(&d[*a..*b])[..20]) };
    Some(Meta { name, hash, files, private: info.get("private").and_then(|x| x.int()) == Some(1) })
}
fn walk(t: &B, at: &str, out: &mut Vec<(String, u64)>) { if let B::Dict(d) = t { for (k, x, _) in d { if k.is_empty() { out.push((at.into(), x.get("length").and_then(|l| l.int()).unwrap_or(0).max(0) as u64)) } else { walk(x, &format!("{at}/{}", String::from_utf8_lossy(k)), out) } } } }
/// The hash inside a magnet link, as servers write it.
pub fn magnet_hash(m: &str) -> Option<String> {
    let h = m.split(['?', '&']).find_map(|p| p.strip_prefix("xt=urn:btih:"))?; if h.len() == 40 { return Some(h.to_lowercase()) } if h.len() != 32 { return None }
    let (mut o, mut n, mut k) = (String::new(), 0u32, 0); for c in h.to_ascii_uppercase().bytes() { let v = match c { b'A'..=b'Z' => c - b'A', b'2'..=b'7' => c - b'2' + 26, _ => return None }; n = n << 5 | v as u32; k += 5; if k >= 8 { k -= 8; o.push_str(&format!("{:02x}", (n >> k) as u8)) } } Some(o)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn reads_both_shapes() {
        let one = b"d8:announce3:url4:infod6:lengthi5e4:name1:a12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee"; let m = parse(one).unwrap(); assert_eq!((m.name.as_str(), m.files.len(), m.files[0].1, m.hash.len()), ("a", 1, 5, 40));
        let two = b"d4:infod5:filesld6:lengthi5e4:pathl1:x1:yeed6:lengthi7e4:pathl1:zeee4:name1:a6:pieces0:7:privatei1eee"; let m = parse(two).unwrap(); assert_eq!(m.files, vec![("a/x/y".to_string(), 5), ("a/z".to_string(), 7)]); assert!(m.private);
        let v2 = b"d4:infod9:file treed1:ad0:d6:lengthi9eeee12:meta versioni2e4:name1:aee"; assert_eq!(parse(v2).unwrap().files, vec![("a".to_string(), 9)]);
        for bad in [&b"d4:info"[..], b"", b"i5e", b"99999999999999999999:a", b"d1:a"] { assert!(parse(bad).is_none()) }
        assert!(parse(&[b'l'; 5000]).is_none());
    }
    #[test] fn magnets() { let h = "0123456789abcdef0123456789abcdef01234567"; assert_eq!(magnet_hash(&format!("magnet:?xt=urn:btih:{}&dn=x", h.to_uppercase())).as_deref(), Some(h)); assert_eq!(magnet_hash("magnet:?xt=urn:btih:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA").as_deref(), Some("0000000000000000000000000000000000000000")); assert_eq!(magnet_hash("x"), None); }
}
