pub mod app_icon;
pub mod dialogs;
pub mod discord_rpc;
pub mod file_assoc;
pub mod hotkeys;
pub mod icon_data;
pub mod md5;
pub mod media_controls;
pub mod paths;
pub mod reveal;
pub mod scrobble;
pub mod single_instance;
pub mod taskbar;
pub mod tray;
pub mod updater;
pub mod window_ops;

pub use app_icon::{encode_ico_multi_size, render_orien_icon_rgba};
pub use dialogs::{
    pick_artwork_image_file, pick_eq_export_file, pick_eq_import_file, pick_ir_file,
    pick_lrc_import_file, pick_m3u_export_file, pick_m3u_import_file, pick_music_folder,
};
pub use discord_rpc::{DiscordActivity, DiscordRpcBridge, lookup_itunes_artwork_url};
pub use file_assoc::{
    SUPPORTED_AUDIO_EXTENSIONS, is_file_associations_registered, register_file_associations,
    unregister_file_associations,
};
pub use hotkeys::GlobalHotkeyBridge;
pub use media_controls::{OsMediaBridge, OsMediaCommand};
pub use paths::AppPaths;
pub use reveal::reveal_in_file_manager;
pub use scrobble::{
    ScrobbleTracker, lastfm_get_session, lastfm_get_token, open_url_in_browser,
    submit_lastfm_now_playing, submit_lastfm_scrobble, submit_listenbrainz_now_playing,
    submit_listenbrainz_scrobble, unix_now_secs, validate_listenbrainz_token,
};
pub use single_instance::{InstanceAcquisition, IpcCommand, SingleInstanceGuard};
pub use taskbar::{TaskbarBridge, TaskbarCommand};
pub use tray::{SystemTrayBridge, TrayCommand, tray_channel};
pub use updater::{UpdateCheckOutcome, UpdateReleaseInfo, check_for_updates};
pub use window_ops::{
    apply_window_icon, hide_window, is_window_visible, set_window_topmost, show_and_focus_window,
};
