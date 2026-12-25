//! Looks for updates as an old version would, for every kind of package, and checks what arrives.
use rustyremote_core::update;
fn main() {
    let mut bad = 0;
    for p in ["-android-arm64-v8a.apk", "-android-armeabi-v7a.apk", "-android-x86_64.apk", "-android-universal.apk", "-windows-x64-setup.exe", "-windows-x86-setup.exe", "-windows-arm64-setup.exe", "-windows-x64-portable.exe", "-windows-x86-portable.exe", "-windows-arm64-portable.exe", "-linux-x86_64.tar.gz", "-linux-aarch64.tar.gz", "-linux-armv7.tar.gz", "-linux-amd64.deb", "-linux-arm64.deb", "-linux-armhf.deb"] {
        match update::check("0.0.1", p, true) {
            Ok(Some(u)) => { let to = std::env::temp_dir().join(&u.name); match update::fetch(&u, &to, &Default::default()) { Ok(()) => println!("ok    {} {} untested={} {} bytes", u.name, u.version, u.untested, u.size), Err(e) => { bad += 1; println!("FAIL  {p}: {e}") } } }
            r => { bad += 1; println!("FAIL  {p}: {r:?}") }
        }
    }
    println!("tested ones only: {:?}", update::check("0.0.1", ".apk", false).map(|u| u.map(|u| u.version))); std::process::exit((bad > 0) as i32)
}
