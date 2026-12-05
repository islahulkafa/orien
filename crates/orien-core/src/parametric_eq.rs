use crate::{EQ_BAND_FREQUENCIES, EqConfig};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EqMode {
    #[default]
    Graphic,
    Parametric,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParametricFilterType {
    #[default]
    Peaking,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
}

impl ParametricFilterType {
    pub const ALL: [Self; 5] = [
        Self::Peaking,
        Self::LowShelf,
        Self::HighShelf,
        Self::LowPass,
        Self::HighPass,
    ];

    pub const fn apo_code(self) -> &'static str {
        match self {
            Self::Peaking => "PK",
            Self::LowShelf => "LSC",
            Self::HighShelf => "HSC",
            Self::LowPass => "LP",
            Self::HighPass => "HP",
        }
    }

    pub const fn short_label(self) -> &'static str {
        self.apo_code()
    }

    pub const fn cycle(self) -> Self {
        match self {
            Self::Peaking => Self::LowShelf,
            Self::LowShelf => Self::HighShelf,
            Self::HighShelf => Self::LowPass,
            Self::LowPass => Self::HighPass,
            Self::HighPass => Self::Peaking,
        }
    }

    pub const fn uses_gain(self) -> bool {
        matches!(self, Self::Peaking | Self::LowShelf | Self::HighShelf)
    }

    pub fn parse_apo(token: &str) -> Option<Self> {
        match token.to_ascii_uppercase().as_str() {
            "PK" | "PEQ" => Some(Self::Peaking),
            "LSC" | "LS" => Some(Self::LowShelf),
            "HSC" | "HS" => Some(Self::HighShelf),
            "LP" | "LPQ" => Some(Self::LowPass),
            "HP" | "HPQ" => Some(Self::HighPass),
            _ => None,
        }
    }
}

impl fmt::Display for ParametricFilterType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.apo_code())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParametricBand {
    pub enabled: bool,
    pub filter_type: ParametricFilterType,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

impl Default for ParametricBand {
    fn default() -> Self {
        Self {
            enabled: true,
            filter_type: ParametricFilterType::Peaking,
            freq_hz: 1000.0,
            gain_db: 0.0,
            q: 1.41,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParametricProfile {
    pub name: String,
    pub preamp_db: f32,
    pub bands: Vec<ParametricBand>,
}

impl Default for ParametricProfile {
    fn default() -> Self {
        Self {
            name: "Custom".to_string(),
            preamp_db: 0.0,
            bands: Vec::new(),
        }
    }
}

/// Parses EqualizerAPO / AutoEQ `.txt` parametric filter definitions.
pub fn parse_equalizer_apo_txt(input: &str) -> Result<(f32, Vec<ParametricBand>), String> {
    let mut preamp_db = 0.0_f32;
    let mut bands = Vec::new();

    for (line_idx, raw_line) in input.lines().enumerate() {
        let stripped = raw_line.split('#').next().unwrap_or("").trim();
        if stripped.is_empty() {
            continue;
        }

        let lower = stripped.to_ascii_lowercase();
        if lower.starts_with("preamp:") {
            let value_part = stripped["preamp:".len()..].trim();
            let first_num = value_part
                .split_whitespace()
                .next()
                .ok_or_else(|| format!("Line {}: missing preamp dB value", line_idx + 1))?;
            let parsed = first_num.parse::<f32>().map_err(|_| {
                format!("Line {}: invalid preamp value '{first_num}'", line_idx + 1)
            })?;
            preamp_db = parsed.clamp(-24.0, 24.0);
            continue;
        }

        if lower.starts_with("filter") {
            let Some((_, rhs)) = stripped.split_once(':') else {
                return Err(format!(
                    "Line {}: expected ':' in Filter line",
                    line_idx + 1
                ));
            };
            let tokens: Vec<&str> = rhs.split_whitespace().collect();
            if tokens.len() < 4 {
                continue;
            }

            let mut idx = 0_usize;
            let enabled = match tokens[idx].to_ascii_uppercase().as_str() {
                "ON" => {
                    idx += 1;
                    true
                }
                "OFF" => {
                    idx += 1;
                    false
                }
                _ => true,
            };

            if idx >= tokens.len() {
                continue;
            }
            let Some(filter_type) = ParametricFilterType::parse_apo(tokens[idx]) else {
                continue;
            };
            idx += 1;

            let mut freq_hz: Option<f32> = None;
            let mut gain_db: f32 = 0.0;
            let mut q: f32 = match filter_type {
                ParametricFilterType::LowPass | ParametricFilterType::HighPass => {
                    std::f32::consts::FRAC_1_SQRT_2
                }
                _ => 1.41,
            };

            while idx < tokens.len() {
                let key = tokens[idx].to_ascii_lowercase();
                match key.as_str() {
                    "fc" if idx + 1 < tokens.len() => {
                        if let Ok(v) = tokens[idx + 1].parse::<f32>() {
                            freq_hz = Some(v.clamp(20.0, 20_000.0));
                        }
                        idx += 2;
                        if idx < tokens.len() && tokens[idx].eq_ignore_ascii_case("hz") {
                            idx += 1;
                        }
                    }
                    "gain" if idx + 1 < tokens.len() => {
                        if let Ok(v) = tokens[idx + 1].parse::<f32>() {
                            gain_db = v.clamp(-24.0, 24.0);
                        }
                        idx += 2;
                        if idx < tokens.len() && tokens[idx].eq_ignore_ascii_case("db") {
                            idx += 1;
                        }
                    }
                    "q" if idx + 1 < tokens.len() => {
                        if let Ok(v) = tokens[idx + 1].parse::<f32>() {
                            q = v.clamp(0.1, 20.0);
                        }
                        idx += 2;
                    }
                    _ => {
                        idx += 1;
                    }
                }
            }

            let Some(fc) = freq_hz else {
                return Err(format!("Line {}: missing Fc frequency", line_idx + 1));
            };
            bands.push(ParametricBand {
                enabled,
                filter_type,
                freq_hz: fc,
                gain_db: if filter_type.uses_gain() {
                    gain_db
                } else {
                    0.0
                },
                q,
            });
        }
    }

    if bands.is_empty() {
        return Err("No valid parametric Filter lines found in file".to_string());
    }

    Ok((preamp_db, bands))
}

/// Serializes parametric EQ settings into EqualizerAPO `.txt` format.
pub fn format_equalizer_apo_txt(preamp_db: f32, bands: &[ParametricBand]) -> String {
    let mut lines = Vec::with_capacity(bands.len() + 1);
    lines.push(format!("Preamp: {preamp_db:.2} dB"));
    for (idx, band) in bands.iter().enumerate() {
        let state = if band.enabled { "ON" } else { "OFF" };
        let code = band.filter_type.apo_code();
        if band.filter_type.uses_gain() {
            lines.push(format!(
                "Filter {}: {state} {code} Fc {:.1} Hz Gain {:.2} dB Q {:.3}",
                idx + 1,
                band.freq_hz,
                band.gain_db,
                band.q,
            ));
        } else {
            lines.push(format!(
                "Filter {}: {state} {code} Fc {:.1} Hz Q {:.3}",
                idx + 1,
                band.freq_hz,
                band.q,
            ));
        }
    }
    lines.join("\n") + "\n"
}

/// Evaluates the combined EQ magnitude response in dB (including preamp) across `freqs_hz`.
pub fn evaluate_eq_response_db(eq: &EqConfig, sample_rate: u32, freqs_hz: &[f32]) -> Vec<f32> {
    let sr = sample_rate.max(8_000) as f64;
    let preamp_db = match eq.mode {
        EqMode::Graphic => eq.preamp_db.clamp(-12.0, 12.0) as f64,
        EqMode::Parametric => eq.parametric_preamp_db.clamp(-24.0, 12.0) as f64,
    };

    let mut coeffs: Vec<(f64, f64, f64, f64, f64)> = Vec::new();
    match eq.mode {
        EqMode::Graphic => {
            let q = std::f64::consts::SQRT_2;
            for (idx, &freq) in EQ_BAND_FREQUENCIES.iter().enumerate() {
                let gain_db = eq.bands_db[idx].clamp(-12.0, 12.0) as f64;
                let f0 = freq as f64;
                if gain_db.abs() >= 0.01 && f0 < 0.45 * sr {
                    coeffs.push(peaking_biquad(f0, gain_db, q, sr));
                }
            }
        }
        EqMode::Parametric => {
            for band in &eq.parametric_bands {
                let f0 = (band.freq_hz as f64).clamp(20.0, 20_000.0);
                let q = (band.q as f64).clamp(0.1, 20.0);
                let gain_db = (band.gain_db as f64).clamp(-24.0, 24.0);
                if !band.enabled || f0 >= 0.45 * sr {
                    continue;
                }
                if band.filter_type.uses_gain() && gain_db.abs() < 0.01 {
                    continue;
                }
                coeffs.push(parametric_biquad(band.filter_type, f0, gain_db, q, sr));
            }
        }
    }

    freqs_hz
        .iter()
        .map(|&f| {
            let w = 2.0 * PI * (f as f64).clamp(10.0, 0.49 * sr) / sr;
            let cos_w = w.cos();
            let sin_w = w.sin();
            let cos_2w = (2.0 * w).cos();
            let sin_2w = (2.0 * w).sin();

            let mut total_mag_sq = 1.0_f64;
            for &(b0, b1, b2, a1, a2) in &coeffs {
                let num_re = b0 + b1 * cos_w + b2 * cos_2w;
                let num_im = -b1 * sin_w - b2 * sin_2w;
                let den_re = 1.0 + a1 * cos_w + a2 * cos_2w;
                let den_im = -a1 * sin_w - a2 * sin_2w;
                let den_sq = (den_re * den_re + den_im * den_im).max(1e-24);
                let num_sq = num_re * num_re + num_im * num_im;
                total_mag_sq *= num_sq / den_sq;
            }
            let filter_db = 10.0 * total_mag_sq.max(1e-24).log10();
            (preamp_db + filter_db) as f32
        })
        .collect()
}

fn peaking_biquad(f0: f64, gain_db: f64, q: f64, sr: f64) -> (f64, f64, f64, f64, f64) {
    let a = 10.0_f64.powf(gain_db / 40.0);
    let w0 = 2.0 * PI * f0 / sr;
    let alpha = w0.sin() / (2.0 * q.max(0.05));
    let cos_w0 = w0.cos();
    let b0 = 1.0 + alpha * a;
    let b1 = -2.0 * cos_w0;
    let b2 = 1.0 - alpha * a;
    let a0 = 1.0 + alpha / a;
    let a1 = -2.0 * cos_w0;
    let a2 = 1.0 - alpha / a;
    (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0)
}

fn parametric_biquad(
    filter_type: ParametricFilterType,
    f0: f64,
    gain_db: f64,
    q: f64,
    sr: f64,
) -> (f64, f64, f64, f64, f64) {
    let w0 = 2.0 * PI * f0 / sr;
    let sin_w0 = w0.sin();
    let cos_w0 = w0.cos();
    let alpha = sin_w0 / (2.0 * q);
    match filter_type {
        ParametricFilterType::Peaking => peaking_biquad(f0, gain_db, q, sr),
        ParametricFilterType::LowShelf => {
            let a = 10.0_f64.powf(gain_db / 40.0);
            let k = 2.0 * a.sqrt() * alpha;
            let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + k);
            let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
            let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - k);
            let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + k;
            let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
            let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - k;
            (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0)
        }
        ParametricFilterType::HighShelf => {
            let a = 10.0_f64.powf(gain_db / 40.0);
            let k = 2.0 * a.sqrt() * alpha;
            let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + k);
            let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
            let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - k);
            let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + k;
            let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
            let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - k;
            (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0)
        }
        ParametricFilterType::LowPass => {
            let b0 = (1.0 - cos_w0) * 0.5;
            let b1 = 1.0 - cos_w0;
            let b2 = (1.0 - cos_w0) * 0.5;
            let a0 = 1.0 + alpha;
            let a1 = -2.0 * cos_w0;
            let a2 = 1.0 - alpha;
            (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0)
        }
        ParametricFilterType::HighPass => {
            let b0 = (1.0 + cos_w0) * 0.5;
            let b1 = -(1.0 + cos_w0);
            let b2 = (1.0 + cos_w0) * 0.5;
            let a0 = 1.0 + alpha;
            let a1 = -2.0 * cos_w0;
            let a2 = 1.0 - alpha;
            (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_autoeq_equalizer_apo_file() {
        let sample = "\
# AutoEQ profile
Preamp: -6.4 dB
Filter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70
Filter 2: ON PK Fc 215 Hz Gain -2.3 dB Q 1.15
Filter 3: OFF PK Fc 3200 Hz Gain 4.1 dB Q 2.40
Filter 4: ON HSC Fc 10000 Hz Gain -1.8 dB Q 0.71
Filter 5: ON LP Fc 16000 Hz Q 0.707
Filter 6: ON HP Fc 25 Hz Q 0.707
";
        let (preamp, bands) = parse_equalizer_apo_txt(sample).unwrap();
        assert!((preamp + 6.4).abs() < 1e-4);
        assert_eq!(bands.len(), 6);
        assert_eq!(bands[0].filter_type, ParametricFilterType::LowShelf);
        assert!(bands[0].enabled);
        assert!((bands[0].freq_hz - 105.0).abs() < 1e-4);
        assert!((bands[0].gain_db - 5.5).abs() < 1e-4);
        assert_eq!(bands[1].filter_type, ParametricFilterType::Peaking);
        assert!(!bands[2].enabled);
        assert_eq!(bands[3].filter_type, ParametricFilterType::HighShelf);
        assert_eq!(bands[4].filter_type, ParametricFilterType::LowPass);
        assert_eq!(bands[5].filter_type, ParametricFilterType::HighPass);
    }

    #[test]
    fn rejects_empty_or_invalid_apo_file() {
        assert!(parse_equalizer_apo_txt("# empty comment\n").is_err());
        assert!(parse_equalizer_apo_txt("Filter 1: ON PK Gain 3.0 dB Q 1.0").is_err());
    }

    #[test]
    fn round_trips_equalizer_apo_txt() {
        let bands = vec![
            ParametricBand {
                enabled: true,
                filter_type: ParametricFilterType::Peaking,
                freq_hz: 1250.0,
                gain_db: -3.25,
                q: 2.1,
            },
            ParametricBand {
                enabled: false,
                filter_type: ParametricFilterType::HighShelf,
                freq_hz: 8500.0,
                gain_db: 2.0,
                q: 0.7,
            },
        ];
        let serialized = format_equalizer_apo_txt(-4.5, &bands);
        let (preamp, parsed) = parse_equalizer_apo_txt(&serialized).unwrap();
        assert!((preamp + 4.5).abs() < 1e-3);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].filter_type, ParametricFilterType::Peaking);
        assert!(!parsed[1].enabled);
        assert!((parsed[1].freq_hz - 8500.0).abs() < 1e-2);
    }

    #[test]
    fn evaluates_graphic_and_parametric_eq_response() {
        let flat = EqConfig::default();
        let resp = evaluate_eq_response_db(&flat, 48_000, &[30.0, 1000.0, 16000.0]);
        assert!(resp.iter().all(|v| v.abs() < 1e-4));

        let mut graphic = EqConfig {
            mode: EqMode::Graphic,
            preamp_db: -2.0,
            ..EqConfig::default()
        };
        graphic.bands_db[5] = 6.0; // 1 kHz
        let g_resp = evaluate_eq_response_db(&graphic, 48_000, &[1000.0]);
        assert!(
            (g_resp[0] - 4.0).abs() < 0.15,
            "1kHz resp was {}",
            g_resp[0]
        );

        let peq = EqConfig {
            mode: EqMode::Parametric,
            parametric_preamp_db: -3.0,
            parametric_bands: vec![
                ParametricBand {
                    enabled: true,
                    filter_type: ParametricFilterType::LowShelf,
                    freq_hz: 150.0,
                    gain_db: 6.0,
                    q: 0.71,
                },
                ParametricBand {
                    enabled: false,
                    filter_type: ParametricFilterType::LowPass,
                    freq_hz: 500.0,
                    gain_db: 0.0,
                    q: 0.707,
                },
            ],
            ..EqConfig::default()
        };
        let p_resp = evaluate_eq_response_db(&peq, 48_000, &[25.0, 10_000.0]);
        assert!(
            (p_resp[0] - 3.0).abs() < 0.25,
            "25Hz resp was {}",
            p_resp[0]
        );
        assert!(
            (p_resp[1] + 3.0).abs() < 0.25,
            "10kHz resp was {}",
            p_resp[1]
        );
    }
}
