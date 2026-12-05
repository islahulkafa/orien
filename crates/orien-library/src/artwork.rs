use crate::LibraryError;
use image::imageops::FilterType;
use orien_core::ArtHash;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtSize {
    Small,
    Large,
}

impl ArtSize {
    fn px(self) -> u32 {
        match self {
            Self::Small => 128,
            Self::Large => 384,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Self::Small => "128",
            Self::Large => "384",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ArtworkCache {
    root: PathBuf,
}

impl ArtworkCache {
    pub fn new(root: PathBuf) -> Self {
        let _ = fs::create_dir_all(&root);
        Self { root }
    }

    pub fn path_for(&self, hash: &ArtHash, size: ArtSize) -> PathBuf {
        let prefix = hash.0.get(..2).unwrap_or("00");
        self.root
            .join(prefix)
            .join(format!("{}_{}.png", hash.0, size.suffix()))
    }

    /// Hashes `raw_bytes` with BLAKE3 and generates 128px and 384px PNG thumbnails if not cached.
    pub fn store_if_missing(&self, raw_bytes: &[u8]) -> Result<ArtHash, LibraryError> {
        let digest = blake3::hash(raw_bytes);
        let hash = ArtHash(digest.to_hex().to_string());

        let small_path = self.path_for(&hash, ArtSize::Small);
        let large_path = self.path_for(&hash, ArtSize::Large);

        if small_path.exists() && large_path.exists() {
            return Ok(hash);
        }

        if let Some(parent) = small_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let img = image::load_from_memory(raw_bytes)?;
        if !large_path.exists() {
            let resized = img.resize_to_fill(
                ArtSize::Large.px(),
                ArtSize::Large.px(),
                FilterType::Lanczos3,
            );
            let tmp = large_path.with_extension("png.tmp");
            resized.save_with_format(&tmp, image::ImageFormat::Png)?;
            fs::rename(tmp, &large_path)?;
        }

        if !small_path.exists() {
            let resized = img.resize_to_fill(
                ArtSize::Small.px(),
                ArtSize::Small.px(),
                FilterType::Lanczos3,
            );
            let tmp = small_path.with_extension("png.tmp");
            resized.save_with_format(&tmp, image::ImageFormat::Png)?;
            fs::rename(tmp, &small_path)?;
        }

        Ok(hash)
    }

    pub fn exists(&self, hash: &ArtHash, size: ArtSize) -> bool {
        self.path_for(hash, size).exists()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Extracts two dominant `(hue, saturation)` pairs (each in `0.0..=1.0`) from the cached 128px thumbnail.
    pub fn extract_dominant_hues(&self, hash: &ArtHash) -> Option<[(f32, f32); 2]> {
        let path = self.path_for(hash, ArtSize::Small);
        let img = image::open(path).ok()?.to_rgb8();

        let mut weights = [0.0_f32; 12];
        let mut hue_sum = [0.0_f32; 12];
        let mut sat_sum = [0.0_f32; 12];

        for pixel in img.pixels().step_by(2) {
            let r = pixel[0] as f32 / 255.0;
            let g = pixel[1] as f32 / 255.0;
            let b = pixel[2] as f32 / 255.0;
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            let delta = max - min;
            if delta < 0.05 {
                continue;
            }
            let l = (max + min) * 0.5;
            let s = delta / (1.0 - (2.0 * l - 1.0).abs()).max(1e-4);
            let mut h = if (max - r).abs() < 1e-5 {
                ((g - b) / delta) % 6.0
            } else if (max - g).abs() < 1e-5 {
                (b - r) / delta + 2.0
            } else {
                (r - g) / delta + 4.0
            } / 6.0;
            if h < 0.0 {
                h += 1.0;
            }

            let lum_weight = 1.0 - (l - 0.5).abs() * 1.4;
            let w = (s * lum_weight).max(0.01);
            let bin = ((h * 12.0).floor() as usize).min(11);
            weights[bin] += w;
            hue_sum[bin] += h * w;
            sat_sum[bin] += s * w;
        }

        let mut order: Vec<usize> = (0..12).collect();
        order.sort_by(|&a, &b| weights[b].total_cmp(&weights[a]));

        let primary_bin = order[0];
        if weights[primary_bin] <= 0.0 {
            return Some([(0.06, 0.35), (0.62, 0.25)]);
        }

        let h1 = (hue_sum[primary_bin] / weights[primary_bin]).fract();
        let s1 = (sat_sum[primary_bin] / weights[primary_bin]).clamp(0.15, 0.85);

        let secondary_bin = order
            .iter()
            .copied()
            .find(|&b| {
                if weights[b] <= 0.05 * weights[primary_bin] {
                    return false;
                }
                let diff = (b as isize - primary_bin as isize).abs();
                let circular = diff.min(12 - diff);
                circular >= 2
            })
            .unwrap_or(primary_bin);

        let (h2, s2) = if secondary_bin != primary_bin && weights[secondary_bin] > 0.0 {
            (
                (hue_sum[secondary_bin] / weights[secondary_bin]).fract(),
                (sat_sum[secondary_bin] / weights[secondary_bin]).clamp(0.15, 0.80),
            )
        } else {
            ((h1 + 0.08).fract(), (s1 * 0.75).max(0.15))
        };

        Some([(h1, s1), (h2, s2)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use std::io::Cursor;

    #[test]
    fn artwork_cache_deduplicates_and_resizes() {
        let dir = std::env::temp_dir().join(format!("orien_art_test_{}", std::process::id()));
        let cache = ArtworkCache::new(dir.clone());

        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(512, 512, Rgba([217, 119, 54, 255]));
        let mut raw = Vec::new();
        img.write_to(&mut Cursor::new(&mut raw), image::ImageFormat::Png)
            .unwrap();

        let h1 = cache.store_if_missing(&raw).unwrap();
        let h2 = cache.store_if_missing(&raw).unwrap();
        assert_eq!(h1, h2);
        assert!(cache.exists(&h1, ArtSize::Small));
        assert!(cache.exists(&h1, ArtSize::Large));

        let small_img = image::open(cache.path_for(&h1, ArtSize::Small)).unwrap();
        assert_eq!(small_img.width(), 128);
        assert_eq!(small_img.height(), 128);

        let _ = fs::remove_dir_all(dir);
    }
}
