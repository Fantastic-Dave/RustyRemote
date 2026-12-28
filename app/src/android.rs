//! The bridge to Android.
use jni::{JNIEnv, JavaVM, objects::{GlobalRef, JClass, JObjectArray, JString}, sys::{jint, jobjectArray}};
use rustyremote_core::fmt;
use std::{path::{Path, PathBuf}, sync::{Mutex, OnceLock}};
static VM: OnceLock<JavaVM> = OnceLock::new(); static SCREEN: OnceLock<GlobalRef> = OnceLock::new(); static DIRS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
fn on<R>(f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<R>) -> Option<R> {
    let mut e = VM.get()?.attach_current_thread().ok()?; let c: &JClass = SCREEN.get()?.as_obj().into(); let r = f(&mut e, c); if e.exception_check().unwrap_or(false) { let _ = e.exception_clear(); return None } r.ok()
}
fn tell(what: &str, t: &str) { on(|e, c| { let t = e.new_string(t)?; e.call_static_method(c, what, "(Ljava/lang/String;)V", &[(&t).into()])?; Ok(()) }); }
pub const MOUSE: bool = false;
pub fn copy(t: &str) { tell("copy", t) }
pub fn share(t: &str) { tell("share", t) }
pub fn open_url(u: &str) { if ["http://", "https://", "magnet:"].iter().any(|p| u.starts_with(p)) { tell("openUrl", u) } }
pub fn pick(many: bool) { on(|e, c| { e.call_static_method(c, "pick", "(Z)V", &[many.into()])?; Ok(()) }); }
pub fn install(f: &Path) { tell("install", &f.to_string_lossy()) }
pub fn keep(name: &str, data: &[u8]) -> Result<String, String> {
    let t = scratch().join("keep"); let _ = std::fs::create_dir_all(scratch()); std::fs::write(&t, data).map_err(|e| e.to_string())?;
    let ok = on(|e, c| { let (p, n) = (e.new_string(t.to_string_lossy())?, e.new_string(name)?); e.call_static_method(c, "keep", "(Ljava/lang/String;Ljava/lang/String;)Z", &[(&p).into(), (&n).into()])?.z() }).unwrap_or(false); let _ = std::fs::remove_file(&t); if ok { Ok("Downloads".into()) } else { Err("Android didn't allow it".into()) }
}
/// Android's own allocator returns memory by itself.
pub fn give_back() {}
pub fn scratch() -> PathBuf { DIRS.get().map(|d| d.1.join("work")).unwrap_or_default() }
pub fn package() -> String { format!("-android-{}.apk", match std::env::consts::ARCH { "aarch64" => "arm64-v8a", "arm" => "armeabi-v7a", "x86" => "x86", _ => "x86_64" }) }
fn text(e: &mut JNIEnv, s: &JString) -> String { e.get_string(s).map(|x| x.into()).unwrap_or_default() }
/// Hands something to the screen. While the app is only just starting there's no screen to take it yet.
fn soon<T: Send + Clone + 'static>(x: T, f: fn(T)) { std::thread::spawn(move || for _ in 0..100 { let y = x.clone(); if crate::android::ready() && slint::invoke_from_event_loop(move || f(y)).is_ok() { return } std::thread::sleep(std::time::Duration::from_millis(100)) }); }
static READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn ready() -> bool { READY.load(std::sync::atomic::Ordering::Relaxed) }
fn log(t: &str) { #[link(name = "log")] unsafe extern "C" { fn __android_log_write(p: i32, tag: *const std::ffi::c_char, t: *const std::ffi::c_char) -> i32; } if let Ok(c) = std::ffi::CString::new(t.replace('\0', "")) { unsafe { __android_log_write(6, c"RustyRemote".as_ptr(), c.as_ptr()); } } }

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_fantasticdave_rustyremote_Native_init<'l>(mut e: JNIEnv<'l>, _c: JClass<'l>, files: JString<'l>, cache: JString<'l>, zone: jint, sdk: jint) {
    fmt::ZONE.store(zone as i64, std::sync::atomic::Ordering::Relaxed); if VM.get().is_some() { return }
    let (files, cache) = (PathBuf::from(text(&mut e, &files)), PathBuf::from(text(&mut e, &cache))); let crash = files.join("crash.txt");
    std::panic::set_hook(Box::new(move |i| { let t = format!("Rusty Remote {} on Android {} (API {sdk})\n{i}\n{}\n", crate::VERSION, std::env::consts::ARCH, std::thread::current().name().unwrap_or("?")); let _ = std::fs::write(&crash, &t); log(&t); }));
    let _ = std::fs::remove_dir_all(cache.join("work")); let _ = DIRS.set((files, cache));
    // Only here is the app's own class loader at hand, so look the class up now and keep it.
    if let Ok(c) = e.find_class("io/github/fantasticdave/rustyremote/MainActivity") && let Ok(g) = e.new_global_ref(c) { let _ = SCREEN.set(g); } if let Ok(vm) = e.get_java_vm() { let _ = VM.set(vm); }
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_fantasticdave_rustyremote_Native_arrived<'l>(mut e: JNIEnv<'l>, _c: JClass<'l>, what: JString<'l>) { let t = text(&mut e, &what); soon(t, crate::ui::arrived) }
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_fantasticdave_rustyremote_Native_installFailed<'l>(mut e: JNIEnv<'l>, _c: JClass<'l>, why: JString<'l>) { let t = text(&mut e, &why); soon(t, crate::ui::install_failed) }
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_fantasticdave_rustyremote_Native_picked<'l>(mut e: JNIEnv<'l>, _c: JClass<'l>, v: jobjectArray) {
    // SAFETY: Android passes a live array of strings.
    let v = unsafe { JObjectArray::from_raw(v) }; let n = e.get_array_length(&v).unwrap_or(0); let mut out = vec![];
    for i in 0..n { if let Ok(o) = e.get_object_array_element(&v, i) { let s = JString::from(o); out.push(PathBuf::from(text(&mut e, &s))); let _ = e.delete_local_ref(s); } } soon(out, crate::ui::picked)
}

#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    use slint::{ComponentHandle, android::android_activity::{MainEvent, PollEvent}};
    static ONE: Mutex<()> = Mutex::new(()); let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    slint::android::init_with_event_listener(app, |e| match e { PollEvent::Main(MainEvent::Stop) => crate::ui::set_visible(false), PollEvent::Main(MainEvent::Start) => crate::ui::set_visible(true), _ => () }).unwrap();
    *i_slint_backend_android_activity::BACK_HOOK.lock().unwrap() = Some(crate::ui::back);
    let Some(d) = DIRS.get() else { return }; let win = crate::ui::open(d.0.clone()); READY.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = win.run(); READY.store(false, std::sync::atomic::Ordering::Relaxed); crate::ui::close();
}
