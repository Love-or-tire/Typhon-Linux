use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::env;
use std::fs;
use std::path::Path;

#[derive(Copy, Clone, PartialEq)]
struct State {
    cost: f32,
    idx: usize,
}
impl Eq for State {}
impl Ord for State {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .partial_cmp(&self.cost)
            .unwrap_or(Ordering::Equal)
    }
}
impl PartialOrd for State {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Computes exact geodesic distance along the Typhon silhouette (horns, neck, coils, tails)
/// from the eye using Dijkstra on the pixel graph, so crimson energy flows organically
/// *along* each individual horn and tail coil into the eye — never as a flat shrinking circle!
fn compute_geodesic_from_eye(
    mask: &[f32],
    cw: usize,
    ch: usize,
    eye_cx: usize,
    eye_cy: usize,
) -> (Vec<f32>, f32) {
    let n = cw * ch;
    let mut dist = vec![f32::INFINITY; n];
    let mut heap = BinaryHeap::new();

    // Seed all mask pixels near the eye (radius 18px) as distance 0
    for dy in -18..=18isize {
        for dx in -18..=18isize {
            let x = eye_cx as isize + dx;
            let y = eye_cy as isize + dy;
            if x >= 0 && y >= 0 && (x as usize) < cw && (y as usize) < ch {
                let idx = (y as usize) * cw + (x as usize);
                if mask[idx] > 0.1 || (dx * dx + dy * dy <= 25) {
                    dist[idx] = 0.0;
                    heap.push(State { cost: 0.0, idx });
                }
            }
        }
    }

    let dirs: [(isize, isize, f32); 8] = [
        (-1, 0, 1.0),
        (1, 0, 1.0),
        (0, -1, 1.0),
        (0, 1, 1.0),
        (-1, -1, std::f32::consts::SQRT_2),
        (1, -1, std::f32::consts::SQRT_2),
        (-1, 1, std::f32::consts::SQRT_2),
        (1, 1, std::f32::consts::SQRT_2),
    ];

    while let Some(State { cost, idx }) = heap.pop() {
        if cost > dist[idx] {
            continue;
        }
        let x = (idx % cw) as isize;
        let y = (idx / cw) as isize;
        for &(dx, dy, step) in &dirs {
            let nx = x + dx;
            let ny = y + dy;
            if nx < 0 || ny < 0 || nx >= cw as isize || ny >= ch as isize {
                continue;
            }
            let nidx = (ny as usize) * cw + (nx as usize);
            // Traverse freely inside the Typhon silhouette; heavy penalty across narrow black gaps
            // so disconnected tail/horn segments still bridge cleanly to the nearest body path
            let penalty = if mask[nidx] > 0.15 { 1.0 } else { 14.0 };
            let next_cost = cost + step * penalty;
            if next_cost < dist[nidx] {
                dist[nidx] = next_cost;
                heap.push(State {
                    cost: next_cost,
                    idx: nidx,
                });
            }
        }
    }

    // Find max geodesic distance among actual silhouette pixels
    let mut max_g = 1.0f32;
    for i in 0..n {
        if mask[i] > 0.2 && dist[i].is_finite() && dist[i] > max_g {
            max_g = dist[i];
        }
    }
    (dist, max_g)
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 6 {
        eprintln!(
            "Usage: typhon-bootgen <flat_960x540.rgba> <embossed_960x540.rgba> <w> <h> <out_dir>"
        );
        std::process::exit(2);
    }
    let flat_path = &args[1];
    let emb_path = &args[2];
    let cw: usize = args[3].parse().expect("width");
    let ch: usize = args[4].parse().expect("height");
    let out_dir = Path::new(&args[5]);
    fs::create_dir_all(out_dir).expect("create out_dir");

    let raw_flat = fs::read(flat_path).expect("read flat rgba");
    let raw_emb = fs::read(emb_path).expect("read embossed rgba");
    let n = cw * ch;
    assert_eq!(raw_flat.len(), n * 4);
    assert_eq!(raw_emb.len(), n * 4);

    // 1. Minimalist silver-white Typhon (no squircle frame, pure emblem on #000000)
    let mut flat_r = vec![0.0f32; n];
    let mut flat_g = vec![0.0f32; n];
    let mut flat_b = vec![0.0f32; n];
    let mut flat_mask = vec![0.0f32; n];

    for i in 0..n {
        let r = raw_flat[i * 4] as f32;
        let g = raw_flat[i * 4 + 1] as f32;
        let b = raw_flat[i * 4 + 2] as f32;
        let a = raw_flat[i * 4 + 3] as f32 / 255.0;
        if a < 0.35 {
            continue;
        }
        let lum = 0.299 * r + 0.587 * g + 0.114 * b;
        let is_crimson = r > 125.0 && (r - g) > 55.0 && (r - b) > 40.0;
        if lum > 130.0 {
            flat_r[i] = (r * 0.92).min(238.0);
            flat_g[i] = (g * 0.94).min(242.0);
            flat_b[i] = (b * 0.98).min(248.0);
            flat_mask[i] = 1.0;
        } else if is_crimson {
            flat_r[i] = 52.0;
            flat_g[i] = 55.0;
            flat_b[i] = 64.0;
            flat_mask[i] = 1.0;
        }
    }

    // 2. Vivid 3D sculpted Typhon with sharp fangs
    let mut emb_r = vec![0.0f32; n];
    let mut emb_g = vec![0.0f32; n];
    let mut emb_b = vec![0.0f32; n];

    let cx = cw as f32 * 0.5;
    let cy = ch as f32 * 0.5;
    let rx_max = cw as f32 * 0.34;
    let ry_max = ch as f32 * 0.48;

    for y in 0..ch {
        let dy = (y as f32 - cy) / ry_max;
        for x in 0..cw {
            let dx = (x as f32 - cx) / rx_max;
            let ell = (dx * dx + dy * dy).sqrt();
            let vig = (1.0 - ((ell - 0.72) / 0.38).clamp(0.0, 1.0)).powf(1.6);

            let idx = y * cw + x;
            let r = raw_emb[idx * 4] as f32;
            let g = raw_emb[idx * 4 + 1] as f32;
            let b = raw_emb[idx * 4 + 2] as f32;
            let lum = 0.299 * r + 0.587 * g + 0.114 * b;

            let bg_floor = 24.0;
            let boost = if lum > bg_floor { 1.30 } else { 0.0 };
            emb_r[idx] = ((r - bg_floor * 0.82).max(0.0) * boost * vig).min(255.0);
            emb_g[idx] = ((g - bg_floor * 0.82).max(0.0) * boost * vig).min(255.0);
            emb_b[idx] = ((b - bg_floor * 0.82).max(0.0) * boost * vig).min(255.0);
        }
    }

    // 3. Locate eye center
    let (mut eye_sx, mut eye_sy, mut eye_w) = (0.0f32, 0.0f32, 0.0f32);
    for y in (ch / 5)..(ch / 2) {
        for x in (cw / 3)..(cw * 2 / 3) {
            let idx = y * cw + x;
            let r = raw_emb[idx * 4] as f32;
            let g = raw_emb[idx * 4 + 1] as f32;
            if r > 150.0 && (r - g) > 70.0 {
                let wt = (r - g) * r;
                eye_sx += x as f32 * wt;
                eye_sy += y as f32 * wt;
                eye_w += wt;
            }
        }
    }
    let eye_cx = if eye_w > 0.0 {
        eye_sx / eye_w
    } else {
        cw as f32 * 0.47
    };
    let eye_cy = if eye_w > 0.0 {
        eye_sy / eye_w
    } else {
        ch as f32 * 0.34
    };

    // 4. Compute exact geodesic flow field along each individual horn & tail coil!
    // Normalize per-region (upper horns vs lower tails) so BOTH horns and tails reach the eye together!
    let (geo_dist, _) =
        compute_geodesic_from_eye(&flat_mask, cw, ch, eye_cx as usize, eye_cy as usize);

    let mut max_horn = 1.0f32;
    let mut max_tail_l = 1.0f32;
    let mut max_tail_r = 1.0f32;
    for y in 0..ch {
        for x in 0..cw {
            let i = y * cw + x;
            if flat_mask[i] > 0.2 && geo_dist[i].is_finite() {
                let d = geo_dist[i];
                if (y as f32) < eye_cy + 15.0 {
                    if d > max_horn {
                        max_horn = d;
                    }
                } else if (x as f32) < cx {
                    if d > max_tail_l {
                        max_tail_l = d;
                    }
                } else if d > max_tail_r {
                    max_tail_r = d;
                }
            }
        }
    }

    // Build normalized flow_order (0.0 at each horn tip & each tail tip -> 1.0 at the eye!)
    let mut flow_order = vec![1.0f32; n];
    for y in 0..ch {
        for x in 0..cw {
            let i = y * cw + x;
            if flat_mask[i] > 0.1 && geo_dist[i].is_finite() {
                let norm_max = if (y as f32) < eye_cy + 15.0 {
                    max_horn
                } else if (x as f32) < cx {
                    max_tail_l
                } else {
                    max_tail_r
                };
                // Smoothly blend norm_max near boundaries to avoid seams
                flow_order[i] = (1.0 - (geo_dist[i] / norm_max)).clamp(0.0, 1.0);
            }
        }
    }

    let neck_x = cw as f32 * 0.52;
    let neck_y = ch as f32 * 0.52;
    let tail_split_y = ch as f32 * 0.56;

    let sample_bilerp = |buf: &[f32], sx: f32, sy: f32| -> f32 {
        if sx < 0.0 || sy < 0.0 || sx >= (cw - 1) as f32 || sy >= (ch - 1) as f32 {
            return 0.0;
        }
        let x0 = sx as usize;
        let y0 = sy as usize;
        let fx = sx - x0 as f32;
        let fy = sy - y0 as f32;
        let i00 = y0 * cw + x0;
        let i10 = i00 + 1;
        let i01 = i00 + cw;
        let i11 = i01 + 1;
        let top = buf[i00] * (1.0 - fx) + buf[i10] * fx;
        let bot = buf[i01] * (1.0 - fx) + buf[i11] * fx;
        top * (1.0 - fy) + bot * fy
    };

    // 144 frames @ 24fps = 6.0 seconds:
    //   Frames 0..95   (0.00..0.66): Boot progress phase (intro silver -> gradual geodesic crimson flow along each horn & tail into eye)
    //   Frames 96..143 (0.66..1.00): Boot completion finale (tilted cross flash + circle ring -> awaken into 3D fangs + head lift & tail sway)
    let total_frames = 144usize;

    for f in 0..total_frames {
        let t = f as f32 / (total_frames - 1) as f32;

        // 0.00..0.14: Minimalist silver Typhon fades in cleanly
        let intro_p = (t / 0.14).clamp(0.0, 1.0);
        let intro_eased = intro_p * intro_p * (3.0 - 2.0 * intro_p);

        // 0.12..0.66: Gradual crimson energy flows ALONG each horn & tail coil tracking boot progress!
        let flow_p = ((t - 0.12) / 0.54).clamp(0.0, 1.0);
        // Gentle linear-eased pacing so it feels steadily tied to boot progress
        let flow_eased = flow_p * 0.75 + (flow_p * flow_p * (3.0 - 2.0 * flow_p)) * 0.25;

        // 0.65..0.84: Rotated 4-point crimson cross flash + crisp expanding circle ring
        let flash_t = ((t - 0.65) / 0.19).clamp(0.0, 1.0);
        let flash_burst = if flash_t <= 0.0 || flash_t >= 1.0 {
            0.0
        } else if flash_t < 0.26 {
            (flash_t / 0.26).powf(0.6)
        } else {
            (1.0 - (flash_t - 0.26) / 0.74).powf(1.65)
        };
        let cross_rot = 0.42 + flash_t * 0.40;
        let (sin_cr, cos_cr) = cross_rot.sin_cos();

        let ring_t = ((t - 0.66) / 0.22).clamp(0.0, 1.0);
        let ring_r = 20.0 + ring_t * (cw as f32 * 0.34);
        let ring_alpha = if ring_t > 0.0 && ring_t < 1.0 {
            (1.0 - ring_t).powf(1.5) * 0.92
        } else {
            0.0
        };

        // 0.68..0.80: Morph from minimalist silver -> vivid 3D sculpted Typhon with sharp fangs
        let morph_p = ((t - 0.68) / 0.12).clamp(0.0, 1.0);
        let morph_eased = morph_p * morph_p * (3.0 - 2.0 * morph_p);
        let eye_on = ((t - 0.65) / 0.08).clamp(0.0, 1.0);

        // 0.70..1.00: Living awakening motion (crouch -> proud head lift + gentle tail sway -> settle)
        let life_t = ((t - 0.70) / 0.30).clamp(0.0, 1.0);
        let life_env = (life_t * std::f32::consts::PI).sin().powf(0.85);
        let head_lift = if life_t <= 0.0 {
            0.0
        } else if life_t < 0.20 {
            -(life_t / 0.20 * std::f32::consts::FRAC_PI_2).sin() * 0.28
        } else {
            let u = (life_t - 0.20) / 0.80;
            (u * std::f32::consts::PI).sin()
        };
        let head_angle = head_lift * 0.068;
        let head_dy_shift = -head_lift * 9.0;
        let stretch_y = 1.0 + head_lift * 0.022;
        let stretch_x = 1.0 - head_lift * 0.012;
        let tail_phase = life_t * std::f32::consts::PI * 2.2;

        let (sin_h, cos_h) = head_angle.sin_cos();
        let ex_rel = eye_cx - neck_x;
        let ey_rel = eye_cy - neck_y;
        let cur_eye_x = neck_x + (ex_rel * cos_h - ey_rel * sin_h) * stretch_x;
        let cur_eye_y = neck_y + (ex_rel * sin_h + ey_rel * cos_h) * stretch_y + head_dy_shift;

        let mut frame = vec![0u8; n * 4];
        for y in 0..ch {
            let yf = y as f32;
            for x in 0..cw {
                let xf = x as f32;

                let mut sx = xf;
                let mut sy = yf;
                if life_t > 0.0 {
                    let head_w = ((neck_y + 45.0 - yf) / 110.0).clamp(0.0, 1.0);
                    let head_w = head_w * head_w * (3.0 - 2.0 * head_w);

                    let tail_w = ((yf - (tail_split_y - 30.0)) / 100.0).clamp(0.0, 1.0);
                    let tail_w = tail_w * tail_w * (3.0 - 2.0 * tail_w);

                    let bx = (sx - neck_x) / stretch_x + neck_x;
                    let by = (sy - neck_y) / stretch_y + neck_y;
                    sx = sx * (1.0 - life_env * 0.7) + bx * (life_env * 0.7);
                    sy = sy * (1.0 - life_env * 0.7) + by * (life_env * 0.7);

                    if head_w > 0.001 {
                        let a = -head_angle * head_w;
                        let (sa, ca) = a.sin_cos();
                        let rx = sx - neck_x;
                        let ry = (sy - head_dy_shift * head_w) - neck_y;
                        sx = neck_x + rx * ca - ry * sa;
                        sy = neck_y + rx * sa + ry * ca;
                    }

                    if tail_w > 0.001 {
                        let wave_x = (tail_phase + (yf - tail_split_y) * 0.032).sin()
                            * 8.5
                            * tail_w
                            * life_env;
                        let wave_y =
                            (tail_phase * 0.85 + (xf - cx) * 0.025).cos() * 4.5 * tail_w * life_env;
                        sx -= wave_x;
                        sy -= wave_y;
                    }
                }

                let fr = sample_bilerp(&flat_r, sx, sy) * intro_eased;
                let fg = sample_bilerp(&flat_g, sx, sy) * intro_eased;
                let fb = sample_bilerp(&flat_b, sx, sy) * intro_eased;
                let fm = sample_bilerp(&flat_mask, sx, sy);

                let er = sample_bilerp(&emb_r, sx, sy);
                let eg = sample_bilerp(&emb_g, sx, sy);
                let eb = sample_bilerp(&emb_b, sx, sy);

                // Per-pixel geodesic transformation wave:
                // Ahead of the red wave -> minimalist silver-white.
                // Right at the red wave -> glowing crimson frontier flowing along each horn & tail.
                // Behind the red wave  -> already transformed into 3D embossed matte black with red accents!
                let s_ord = sample_bilerp(&flow_order, sx, sy);
                let delta = flow_eased - s_ord;

                let local_morph = if flow_p <= 0.0 {
                    0.0
                } else {
                    let wave_m = ((delta + 0.04) / 0.14).clamp(0.0, 1.0);
                    let wave_m = wave_m * wave_m * (3.0 - 2.0 * wave_m);
                    wave_m.max(morph_eased)
                };

                // Suppress eye crimson until flash ignition so eye erupts cleanly at convergence
                let mut r = fr * (1.0 - local_morph) + er * local_morph;
                let mut g = fg * (1.0 - local_morph) + eg * local_morph;
                let mut b = fb * (1.0 - local_morph) + eb * local_morph;

                // Bright crimson energy frontier strictly along the dragon's body & horns (never background)
                if flow_p > 0.0 && morph_eased < 0.98 && fm > 0.18 && delta > -0.05 && delta < 0.15
                {
                    let wave = if delta < 0.02 {
                        ((delta + 0.05) / 0.07).clamp(0.0, 1.0)
                    } else {
                        (1.0 - (delta - 0.02) / 0.13).clamp(0.0, 1.0).powf(1.3)
                    };
                    let glow = wave * (1.0 - morph_eased);
                    r = (r + 255.0 * glow * 1.15).min(255.0);
                    g = (g * (1.0 - glow * 0.55) + 26.0 * glow).min(255.0);
                    b = (b * (1.0 - glow * 0.50) + 65.0 * glow).min(255.0);
                }

                // Rotated 4-point crimson cross flash + crisp circle ring + glowing eye
                let dx = xf - cur_eye_x;
                let dy = yf - cur_eye_y;
                let d = (dx * dx + dy * dy).sqrt();

                if eye_on > 0.0 && d < 76.0 {
                    let fall = (1.0 - d / 76.0).powi(3) * 0.55 * eye_on;
                    r = (r + 245.0 * fall).min(255.0);
                    g = (g + 22.0 * fall).min(255.0);
                    b = (b + 58.0 * fall).min(255.0);
                }

                if flash_burst > 0.01 {
                    let rx = (dx * cos_cr - dy * sin_cr).abs();
                    let ry = (dx * sin_cr + dy * cos_cr).abs();
                    let arm_len = 255.0 * flash_burst + 45.0;
                    let arm_thick = 10.0 * flash_burst + 2.5;

                    let a1 = if rx < arm_len && ry < arm_thick {
                        (1.0 - rx / arm_len).powi(2) * (1.0 - ry / arm_thick).powi(3)
                    } else {
                        0.0
                    };
                    let a2 = if ry < arm_len && rx < arm_thick {
                        (1.0 - ry / arm_len).powi(2) * (1.0 - rx / arm_thick).powi(3)
                    } else {
                        0.0
                    };
                    let core = if d < 95.0 {
                        (1.0 - d / 95.0).powi(3) * 1.35
                    } else {
                        0.0
                    };

                    let cross_glow = (a1 + a2) * 1.45 * flash_burst + core * flash_burst;
                    if cross_glow > 0.001 {
                        r = (r + 255.0 * cross_glow).min(255.0);
                        g = (g + (75.0 + 140.0 * core) * cross_glow).min(255.0);
                        b = (b + (100.0 + 130.0 * core) * cross_glow).min(255.0);
                    }
                }

                if ring_alpha > 0.01 {
                    let rd = (d - ring_r).abs();
                    if rd < 14.0 {
                        let ring = (1.0 - rd / 14.0).powi(2) * ring_alpha;
                        r = (r + 255.0 * ring).min(255.0);
                        g = (g + 38.0 * ring).min(255.0);
                        b = (b + 78.0 * ring).min(255.0);
                    }
                }

                let oi = (y * cw + x) * 4;
                frame[oi] = r.clamp(0.0, 255.0) as u8;
                frame[oi + 1] = g.clamp(0.0, 255.0) as u8;
                frame[oi + 2] = b.clamp(0.0, 255.0) as u8;
                frame[oi + 3] = 255;
            }
        }

        fs::write(out_dir.join(format!("frame-{f:03}.rgba")), &frame).expect("write frame");
    }

    println!("Generated {total_frames} geodesic Typhon boot frames");
}
