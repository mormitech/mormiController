fn main() {
    println!("cargo:rerun-if-changed=packaging/mormicontroller.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && cfg!(windows) {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/mormicontroller.ico");
        res.set("ProductName", "mormiController");
        res.set("FileDescription", "mormiController");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no icon: {e}");
        }
    }
}
