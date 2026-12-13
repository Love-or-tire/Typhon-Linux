//! MediaPipe's two hand models run by `tract`: find a palm, then follow its 21 joints.
//! The geometry follows MediaPipe's hand landmarker graph (same crop sizes and thresholds).

use anyhow::{Context, Result};
use std::f32::consts::PI;
use std::io::Read;
use std::path::Path;
use tract_tflite::prelude::*;

const PALM_SIZE: usize = 192;
const HAND_SIZE: usize = 224;
const MIN_PALM: f32 = 0.55;
const MIN_PRESENCE: f32 = 0.55;

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// A rotated square in image pixels.
#[derive(Clone, Copy, Debug)]
struct Rect {
    cx: f32,
    cy: f32,
    size: f32,
    rotation: f32,
}

impl Rect {
    /// Position `(u, v)` of the square, both in 0..1, as image pixels.
    fn to_image(self, u: f32, v: f32) -> (f32, f32) {
        let (sin, cos) = self.rotation.sin_cos();
        let (dx, dy) = ((u - 0.5) * self.size, (v - 0.5) * self.size);
        (self.cx + dx * cos - dy * sin, self.cy + dx * sin + dy * cos)
    }

    /// MediaPipe's rect transformation: shift along the hand, make square, enlarge.
    fn around(center: (f32, f32), w: f32, h: f32, rotation: f32, shift: f32, scale: f32) -> Rect {
        let (sin, cos) = rotation.sin_cos();
        Rect {
            cx: center.0 - h * shift * sin,
            cy: center.1 + h * shift * cos,
            size: w.max(h) * scale,
            rotation,
        }
    }
}

/// The angle that stands the line from `base` to `top` upright.
fn upright_angle(base: (f32, f32), top: (f32, f32)) -> f32 {
    let angle = PI / 2.0 - (-(top.1 - base.1)).atan2(top.0 - base.0);
    angle - 2.0 * PI * ((angle + PI) / (2.0 * PI)).floor()
}

/// Bilinear crop of the square to `n`x`n` RGB floats in 0..1; outside the image is black.
fn crop(image: &Image, rect: Rect, n: usize) -> Vec<f32> {
    let mut out = vec![0.0; n * n * 3];
    let pixel = |x: isize, y: isize, c: usize| -> f32 {
        if x < 0 || y < 0 || x >= image.width as isize || y >= image.height as isize {
            0.0
        } else {
            f32::from(image.rgb[(y as usize * image.width + x as usize) * 3 + c])
        }
    };
    for row in 0..n {
        for col in 0..n {
            let (x, y) =
                rect.to_image((col as f32 + 0.5) / n as f32, (row as f32 + 0.5) / n as f32);
            let (x, y) = (x - 0.5, y - 0.5);
            let (x0, y0) = (x.floor() as isize, y.floor() as isize);
            let (fx, fy) = (x - x0 as f32, y - y0 as f32);
            for c in 0..3 {
                let top = pixel(x0, y0, c) * (1.0 - fx) + pixel(x0 + 1, y0, c) * fx;
                let low = pixel(x0, y0 + 1, c) * (1.0 - fx) + pixel(x0 + 1, y0 + 1, c) * fx;
                out[(row * n + col) * 3 + c] = (top * (1.0 - fy) + low * fy) / 255.0;
            }
        }
    }
    out
}

/// Centres of the palm detector's anchors: a 24x24 grid with 2 per cell, then 12x12 with 6.
fn anchors() -> Vec<(f32, f32)> {
    [(24usize, 2usize), (12, 6)]
        .into_iter()
        .flat_map(|(grid, per_cell)| {
            (0..grid * grid * per_cell).map(move |i| {
                let cell = i / per_cell;
                (
                    ((cell % grid) as f32 + 0.5) / grid as f32,
                    ((cell / grid) as f32 + 0.5) / grid as f32,
                )
            })
        })
        .collect()
}

type Model = std::sync::Arc<TypedRunnableModel>;

fn load(task: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Result<Model> {
    let mut bytes = Vec::new();
    task.by_name(name)?.read_to_end(&mut bytes)?;
    tract_tflite::tflite()
        .model_for_read(&mut bytes.as_slice())?
        .into_optimized()?
        .into_runnable()
}

pub struct Tracker {
    palm: Model,
    hand: Model,
    anchors: Vec<(f32, f32)>,
    /// Where the hand was in the last frame.
    last: Option<Rect>,
}

impl Tracker {
    /// `path` is MediaPipe's `hand_landmarker.task`, a zip of the two models.
    pub fn open(path: &Path) -> Result<Self> {
        let file = std::fs::File::open(path).with_context(|| path.display().to_string())?;
        let mut task = zip::ZipArchive::new(file)?;
        Ok(Self {
            palm: load(&mut task, "hand_detector.tflite")?,
            hand: load(&mut task, "hand_landmarks_detector.tflite")?,
            anchors: anchors(),
            last: None,
        })
    }

    fn run(model: &Model, pixels: Vec<f32>, n: usize) -> Result<TVec<TValue>> {
        let input = Tensor::from_shape(&[1, n, n, 3], &pixels)?;
        model.run(tvec!(input.into()))
    }

    /// The best palm in the whole frame, as the square the joint model looks at.
    fn find_palm(&self, image: &Image) -> Result<Option<Rect>> {
        let frame = Rect {
            cx: image.width as f32 / 2.0,
            cy: image.height as f32 / 2.0,
            size: image.width.max(image.height) as f32,
            rotation: 0.0,
        };
        let out = Self::run(&self.palm, crop(image, frame, PALM_SIZE), PALM_SIZE)?;
        let boxes = out[0].to_plain_array_view::<f32>()?;
        let scores = out[1].to_plain_array_view::<f32>()?;
        let Some((best, logit)) = scores
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
        else {
            return Ok(None);
        };
        if 1.0 / (1.0 + (-logit).exp()) < MIN_PALM {
            return Ok(None);
        }
        let raw = |i: usize| boxes[[0, best, i]] / PALM_SIZE as f32;
        let anchor = self.anchors[best];
        let at = |x: f32, y: f32| frame.to_image(x, y);
        let center = at(raw(0) + anchor.0, raw(1) + anchor.1);
        // keypoints: 0 is the wrist, 2 the base of the middle finger
        let wrist = at(raw(4) + anchor.0, raw(5) + anchor.1);
        let middle = at(raw(8) + anchor.0, raw(9) + anchor.1);
        Ok(Some(Rect::around(
            center,
            raw(2) * frame.size,
            raw(3) * frame.size,
            upright_angle(wrist, middle),
            -0.5,
            2.6,
        )))
    }

    /// The square for the next frame, from the palm joints of this one.
    fn follow(joints: &[(f32, f32)]) -> Rect {
        let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let rotation = upright_angle(joints[0], mid(mid(joints[6], joints[14]), joints[10]));
        let (sin, cos) = rotation.sin_cos();
        let (mut low, mut high) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for i in [0, 1, 2, 3, 5, 6, 9, 10, 13, 14, 17, 18] {
            let (x, y) = joints[i];
            // into the upright frame
            let p = (x * cos + y * sin, -x * sin + y * cos);
            low = (low.0.min(p.0), low.1.min(p.1));
            high = (high.0.max(p.0), high.1.max(p.1));
        }
        let c = mid(low, high);
        let center = (c.0 * cos - c.1 * sin, c.0 * sin + c.1 * cos);
        Rect::around(center, high.0 - low.0, high.1 - low.1, rotation, -0.1, 2.0)
    }

    /// The 21 joints as fractions of the frame, or `None` without a hand.
    pub fn joints(&mut self, image: &Image) -> Result<Option<[(f32, f32); 21]>> {
        let rect = match self.last.take() {
            Some(rect) => Some(rect),
            None => self.find_palm(image)?,
        };
        let Some(rect) = rect else {
            return Ok(None);
        };
        let out = Self::run(&self.hand, crop(image, rect, HAND_SIZE), HAND_SIZE)?;
        let presence = out[1].to_plain_array_view::<f32>()?;
        if presence.iter().next().is_none_or(|p| *p < MIN_PRESENCE) {
            return Ok(None);
        }
        let raw = out[0].to_plain_array_view::<f32>()?;
        let mut pixels = [(0.0, 0.0); 21];
        for (i, joint) in pixels.iter_mut().enumerate() {
            *joint = rect.to_image(
                raw[[0, i * 3]] / HAND_SIZE as f32,
                raw[[0, i * 3 + 1]] / HAND_SIZE as f32,
            );
        }
        self.last = Some(Self::follow(&pixels));
        Ok(Some(pixels.map(|(x, y)| {
            (x / image.width as f32, y / image.height as f32)
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_one_anchor_per_model_row() {
        let a = anchors();
        assert_eq!(a.len(), 2016);
        assert_eq!(a[0], (0.5 / 24.0, 0.5 / 24.0));
        assert_eq!(a[2015], (11.5 / 12.0, 11.5 / 12.0));
    }

    #[test]
    fn upright_hands_need_no_rotation() {
        assert!(upright_angle((0.0, 10.0), (0.0, 0.0)).abs() < 1e-5);
        assert!((upright_angle((0.0, 0.0), (10.0, 0.0)) - PI / 2.0).abs() < 1e-5);
    }

    #[test]
    fn crop_of_the_whole_image_keeps_its_pixels() {
        let image = Image {
            width: 2,
            height: 2,
            rgb: vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255],
        };
        let whole = Rect {
            cx: 1.0,
            cy: 1.0,
            size: 2.0,
            rotation: 0.0,
        };
        let out = crop(&image, whole, 2);
        let expected: Vec<f32> = image.rgb.iter().map(|&v| f32::from(v) / 255.0).collect();
        assert_eq!(out, expected);
    }

    /// Needs the model, which is not in the repository: `SHAREBYHAND_MODEL=…`.
    #[test]
    fn finds_no_hand_in_a_black_frame() {
        let Some(path) = std::env::var_os("SHAREBYHAND_MODEL") else {
            return;
        };
        let mut tracker = Tracker::open(Path::new(&path)).unwrap();
        let image = Image {
            width: 320,
            height: 240,
            rgb: vec![0; 320 * 240 * 3],
        };
        assert!(tracker.joints(&image).unwrap().is_none());
    }
}
