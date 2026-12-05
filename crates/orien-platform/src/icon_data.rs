/// Renders Orien's geometric emblem (dark slate rounded tile, off-white ring with inner bridge,
/// and warm-amber top-right shifted arc with uniform parallel gaps) as top-down RGBA8 bytes
/// (`size * size * 4`) using 4x supersampled anti-aliasing.
pub fn render_orien_icon_rgba(size: u32) -> Vec<u8> {
    render_icon_rgba(size, true)
}

/// Renders Orien's tray emblem without a background tile and scaled up to fill the tray slot.
pub fn render_orien_tray_icon_rgba(size: u32) -> Vec<u8> {
    render_icon_rgba(size, false)
}

fn render_icon_rgba(size: u32, with_tile: bool) -> Vec<u8> {
    let s = size.max(1) as usize;
    let mut out = vec![0_u8; s * s * 4];
    let sub = 4_usize;
    let sub_inv = 1.0 / (sub * sub) as f32;

    let bg = (22.0_f32, 24.0_f32, 27.0_f32); // #16181B
    let ring_col = (236.0_f32, 238.0_f32, 241.0_f32); // #ECEEF1
    let accent_col = (217.0_f32, 119.0_f32, 54.0_f32); // #D97736

    let (cx, cy, r_in, r_out, r_bridge, gap) = if with_tile {
        (
            -0.055_f32, 0.055_f32, 0.41_f32, 0.67_f32, 0.495_f32, 0.072_f32,
        )
    } else {
        (
            -0.07_f32, 0.07_f32, 0.46_f32, 0.75_f32, 0.555_f32, 0.085_f32,
        )
    };
    let r_arc_in = r_bridge + gap;
    let r_arc_out = r_arc_in + (r_out - r_in);

    // 45 deg rotation aligns sector bisector (-45 deg in screen space) with +u axis.
    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
    let sin_30 = 0.5_f32;
    let cos_30 = 0.866_025_4_f32;

    for y in 0..s {
        for x in 0..s {
            let mut r_acc = 0.0_f32;
            let mut g_acc = 0.0_f32;
            let mut b_acc = 0.0_f32;
            let mut a_acc = 0.0_f32;

            for sy in 0..sub {
                for sx in 0..sub {
                    let fx = ((x as f32 + (sx as f32 + 0.5) / sub as f32) / s as f32) * 2.0 - 1.0;
                    let fy = ((y as f32 + (sy as f32 + 0.5) / sub as f32) / s as f32) * 2.0 - 1.0;

                    let px = fx - cx;
                    let py = fy - cy;
                    let r = (px * px + py * py).sqrt();

                    // Rotate by +45 deg so (-45 deg) bisector maps to +u.
                    let u = (px - py) * inv_sqrt2;
                    let v = (px + py) * inv_sqrt2;
                    let d_edge = -sin_30 * u + cos_30 * v.abs();

                    let in_arc = u > 0.0 && d_edge <= 0.0 && (r_arc_in..=r_arc_out).contains(&r);
                    let in_cutout = u > 0.0 && d_edge < gap && r > r_bridge;
                    let in_ring = (r_in..=r_out).contains(&r) && !in_cutout;

                    if with_tile {
                        if rounded_rect_sdf(fx, fy, 0.97, 0.97, 0.22) <= 0.0 {
                            a_acc += 1.0;
                            let (r_c, g_c, b_c) = if in_arc {
                                accent_col
                            } else if in_ring {
                                ring_col
                            } else {
                                bg
                            };
                            r_acc += r_c;
                            g_acc += g_c;
                            b_acc += b_c;
                        }
                    } else if in_arc || in_ring {
                        a_acc += 1.0;
                        let (r_c, g_c, b_c) = if in_arc { accent_col } else { ring_col };
                        r_acc += r_c;
                        g_acc += g_c;
                        b_acc += b_c;
                    }
                }
            }

            let alpha = (a_acc * sub_inv).clamp(0.0, 1.0);
            let idx = (y * s + x) * 4;
            if a_acc > 0.0 {
                out[idx] = (r_acc / a_acc).round().clamp(0.0, 255.0) as u8;
                out[idx + 1] = (g_acc / a_acc).round().clamp(0.0, 255.0) as u8;
                out[idx + 2] = (b_acc / a_acc).round().clamp(0.0, 255.0) as u8;
                out[idx + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    out
}

/// Encodes a multi-size Windows `.ico` container (`16`, `32`, `48`, `256` px 32-bit BGRA DIB frames).
pub fn encode_ico_multi_size() -> Vec<u8> {
    let sizes = [16_u32, 32, 48, 256];
    let mut frames: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());

    for sz in sizes {
        let rgba = render_orien_icon_rgba(sz);
        frames.push((sz, encode_dib_frame(&rgba, sz)));
    }

    let count = frames.len() as u16;
    let header_len = 6 + (frames.len() * 16);
    let mut ico = Vec::with_capacity(header_len + frames.iter().map(|f| f.1.len()).sum::<usize>());

    ico.extend_from_slice(&0_u16.to_le_bytes());
    ico.extend_from_slice(&1_u16.to_le_bytes());
    ico.extend_from_slice(&count.to_le_bytes());

    let mut offset = header_len as u32;
    for (sz, data) in &frames {
        let dim = if *sz >= 256 { 0_u8 } else { *sz as u8 };
        ico.push(dim);
        ico.push(dim);
        ico.push(0);
        ico.push(0);
        ico.extend_from_slice(&1_u16.to_le_bytes());
        ico.extend_from_slice(&32_u16.to_le_bytes());
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }

    for (_, data) in frames {
        ico.extend_from_slice(&data);
    }

    ico
}

pub fn encode_dib_frame(rgba: &[u8], size: u32) -> Vec<u8> {
    let s = size as usize;
    let and_stride = s.div_ceil(32) * 4;
    let xor_bytes = s * s * 4;
    let and_bytes = and_stride * s;
    let mut out = Vec::with_capacity(40 + xor_bytes + and_bytes);

    out.extend_from_slice(&40_u32.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&32_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&((xor_bytes + and_bytes) as u32).to_le_bytes());
    out.extend_from_slice(&0_i32.to_le_bytes());
    out.extend_from_slice(&0_i32.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());

    for y in (0..s).rev() {
        for x in 0..s {
            let idx = (y * s + x) * 4;
            out.push(rgba[idx + 2]);
            out.push(rgba[idx + 1]);
            out.push(rgba[idx]);
            out.push(rgba[idx + 3]);
        }
    }

    out.resize(out.len() + and_bytes, 0);
    out
}

fn rounded_rect_sdf(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let qx = px.abs() - (half_w - radius);
    let qy = py.abs() - (half_h - radius);
    let out_dist = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    out_dist + qx.max(qy).min(0.0) - radius
}
