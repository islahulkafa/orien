/// Renders Orien's geometric emblem (dark slate rounded tile, subtle ring, warm-amber play prism)
/// as top-down RGBA8 bytes (`size * size * 4`) using 4x supersampled anti-aliasing.
pub fn render_orien_icon_rgba(size: u32) -> Vec<u8> {
    let s = size.max(1) as usize;
    let mut out = vec![0_u8; s * s * 4];
    let sub = 4_usize;
    let sub_inv = 1.0 / (sub * sub) as f32;

    let bg = (22.0_f32, 22.0_f32, 26.0_f32);
    let ring = (48.0_f32, 48.0_f32, 58.0_f32);
    let accent = (229.0_f32, 128.0_f32, 58.0_f32);

    let p0 = (-0.20_f32, -0.32_f32);
    let p1 = (-0.20_f32, 0.32_f32);
    let p2 = (0.36_f32, 0.0_f32);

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

                    if rounded_rect_sdf(fx, fy, 0.92, 0.92, 0.24) <= 0.0 {
                        a_acc += 1.0;
                        let dist = (fx * fx + fy * fy).sqrt();
                        let on_ring = (0.58..=0.66).contains(&dist);
                        let in_tri = point_in_triangle((fx, fy), p0, p1, p2);

                        let (r, g, b) = if in_tri {
                            accent
                        } else if on_ring {
                            ring
                        } else {
                            bg
                        };
                        r_acc += r;
                        g_acc += g;
                        b_acc += b;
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

fn point_in_triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let sign = |p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)| -> f32 {
        (p1.0 - p3.0) * (p2.1 - p3.1) - (p2.0 - p3.0) * (p1.1 - p3.1)
    };
    let d1 = sign(p, a, b);
    let d2 = sign(p, b, c);
    let d3 = sign(p, c, a);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}
