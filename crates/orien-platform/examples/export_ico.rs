use std::path::PathBuf;

fn main() {
    let out_path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("orien.ico"));
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).expect("failed to create output directory");
    }
    let bytes = orien_platform::encode_ico_multi_size();
    std::fs::write(&out_path, bytes).expect("failed to write .ico file");
}
