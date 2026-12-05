use directories::ProjectDirs;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_file: PathBuf,
    pub database_file: PathBuf,
    pub artwork_cache_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let proj = ProjectDirs::from("io", "orien", "Orien")
            .expect("unable to resolve platform application directories");

        let config_dir = proj.config_dir().to_path_buf();
        let data_dir = proj.data_local_dir().to_path_buf();
        let cache_dir = proj.cache_dir().to_path_buf();

        let _ = fs::create_dir_all(&config_dir);
        let _ = fs::create_dir_all(&data_dir);
        let artwork_cache_dir = cache_dir.join("artwork");
        let _ = fs::create_dir_all(&artwork_cache_dir);

        Self {
            config_file: config_dir.join("config.toml"),
            database_file: data_dir.join("library.db"),
            artwork_cache_dir,
        }
    }
}
