#[cfg(target_os = "windows")]
#[path = "../orien-platform/src/icon_data.rs"]
#[allow(dead_code)]
mod icon_data;

fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=../orien-platform/src/icon_data.rs");
        let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR missing"));
        let ico_path = out_dir.join("orien.ico");
        let ico_bytes = icon_data::encode_ico_multi_size();
        std::fs::write(&ico_path, ico_bytes).expect("failed to write generated orien.ico");

        let mut res = winresource::WindowsResource::new();
        res.set_icon(&ico_path.to_string_lossy());
        res.set("ProductName", "Orien");
        res.set("FileDescription", "Orien Music Player");
        res.set("LegalCopyright", "Copyright (c) 2026 Islahul Kafa");
        res.set("OriginalFilename", "orien.exe");
        res.compile()
            .expect("failed to compile Windows icon resource");
    }
}
