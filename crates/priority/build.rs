fn main() {
    println!("cargo::rerun-if-changed=../../assets/priority.ico");

    #[cfg(windows)]
    {
        if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("../../assets/priority.ico");
            res.set("FileDescription", "Priority Activity Tracker");
            res.set("ProductName", "Priority");
            res.set("CompanyName", "Priority");
            res.set("OriginalFilename", "priority.exe");
            res.set("InternalName", "Priority");
            res.compile()
                .expect("compile Windows icon and version resource");
        }
    }
}
