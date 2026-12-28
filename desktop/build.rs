fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    // Building for Windows on another system is possible, so ask for the target.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.set("ProductName", "Cat Cursor");
        resource.set("FileDescription", "Cat Cursor");
        resource.compile().expect("the icon can be embedded");
    }
}
