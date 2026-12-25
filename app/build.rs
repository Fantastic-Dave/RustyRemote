fn main() {
    slint_build::compile_with_config("ui/main.slint", slint_build::CompilerConfiguration::new().with_style("fluent".into())).unwrap();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=../desktop/icon.ico");
        let mut r = winresource::WindowsResource::new();
        r.set_icon("../desktop/icon.ico").set("ProductName", "Rusty Remote").set("FileDescription", "Rusty Remote").set("OriginalFilename", "RustyRemote.exe");
        r.compile().unwrap();
    }
}
