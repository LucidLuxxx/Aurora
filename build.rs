// Embeds assets/icon.ico into aurora.exe (Windows only). Never fails the build.
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Aurora");
        res.set("FileDescription", "Aurora Music Player");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed exe icon: {e}");
        }
    }
}
