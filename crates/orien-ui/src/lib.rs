pub mod components;
pub mod icons;
pub mod theme;

pub use components::{
    AudioMeterPanel, Button, ButtonVariant, ContextMenu, EqCurveGraph, IconButton, SegmentButton,
    SegmentedTray, Slider, SpectrumBar, TextInput, Titlebar, ToggleSwitch, VerticalSlider,
    WaveformBar, create_text_input,
};
pub use icons::{Icon, OrienAssets};
pub use theme::{FONT_MONO, FONT_SANS, Theme};

/// Formats milliseconds as `M:SS` or `H:MM:SS` for tabular display.
pub fn format_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1_000;
    let hours = total_secs / 3_600;
    let mins = (total_secs % 3_600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}
