//! Embeds the Karalume icon and version info into the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/karalume.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/karalume.ico");
        res.set("ProductName", "Karalume");
        res.set("FileDescription", "Karalume");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the app icon: {e}");
        }
    }
}
