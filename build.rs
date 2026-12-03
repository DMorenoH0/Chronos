fn main() {
    println!("cargo:rerun-if-changed=assets/chronos.manifest");
    println!("cargo:rerun-if-changed=assets/icons/chronos.ico");

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icons/chronos.ico");
        res.set_manifest_file("assets/chronos.manifest");
        res.set("ProductName", "Chronos");
        res.set("FileDescription", "Chronos — Windows Screen Time Tracker");
        res.set("CompanyName", "Chronos contributors");
        res.set("LegalCopyright", "MIT License");
        res.set("OriginalFilename", "Chronos.exe");
        res.set("InternalName", "Chronos");
        res.set("ProductVersion", "1.1.0");
        res.set("FileVersion", "1.1.0.0");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource failed: {err}");
        }
    }
}
