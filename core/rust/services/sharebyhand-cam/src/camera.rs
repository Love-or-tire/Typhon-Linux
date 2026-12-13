//! Frames from the first webcam that offers YUYV or MJPEG.

use crate::hand::Image;
use anyhow::{anyhow, Result};
use linuxvideo::format::{PixFormat, PixelFormat};
use linuxvideo::stream::ReadStream;
use linuxvideo::{BufType, Device};
use std::io;
use std::path::PathBuf;

pub struct Camera {
    stream: ReadStream,
    format: PixelFormat,
    width: usize,
    height: usize,
}

fn open(path: PathBuf) -> Result<Camera> {
    let device = Device::open(&path)?;
    let offered: Vec<PixelFormat> = device
        .formats(BufType::VIDEO_CAPTURE)
        .filter_map(|f| f.ok().map(|f| f.pixel_format()))
        .collect();
    let format = [PixelFormat::YUYV, PixelFormat::MJPG]
        .into_iter()
        .find(|f| offered.contains(f))
        .ok_or_else(|| anyhow!("no usable format"))?;
    let capture = device.video_capture(PixFormat::new(320, 240, format))?;
    let (width, height) = (
        capture.format().width() as usize,
        capture.format().height() as usize,
    );
    Ok(Camera {
        stream: capture.into_stream()?,
        format,
        width,
        height,
    })
}

impl Camera {
    /// Laptops with an infrared camera often put the colour one at index 1 or 2.
    pub fn first() -> Option<Camera> {
        (0..4).find_map(|i| open(PathBuf::from(format!("/dev/video{i}"))).ok())
    }

    pub fn frame(&mut self) -> Result<Image> {
        let (width, height, format) = (self.width, self.height, self.format);
        let image = self.stream.dequeue(|buf| {
            if format == PixelFormat::YUYV {
                yuyv(&buf, width, height)
            } else {
                jpeg(&buf)
            }
            .ok_or_else(|| io::Error::other("bad frame"))
        })?;
        Ok(image)
    }
}

/// BT.601 limited range, as webcams send it.
fn yuyv(data: &[u8], width: usize, height: usize) -> Option<Image> {
    let data = data.get(..width * height * 2)?;
    let mut rgb = Vec::with_capacity(width * height * 3);
    for pair in data.chunks_exact(4) {
        let (u, v) = (f32::from(pair[1]) - 128.0, f32::from(pair[3]) - 128.0);
        for y in [pair[0], pair[2]] {
            let y = 1.164 * (f32::from(y) - 16.0);
            for c in [y + 1.596 * v, y - 0.392 * u - 0.813 * v, y + 2.017 * u] {
                rgb.push(c.clamp(0.0, 255.0) as u8);
            }
        }
    }
    Some(Image { width, height, rgb })
}

fn jpeg(data: &[u8]) -> Option<Image> {
    let mut decoder = zune_jpeg::JpegDecoder::new(data);
    let rgb = decoder.decode().ok()?;
    let (width, height) = decoder.dimensions()?;
    (rgb.len() == width * height * 3).then_some(Image { width, height, rgb })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_white_and_black() {
        let image = yuyv(&[235, 128, 16, 128], 2, 1).unwrap();
        assert_eq!(image.rgb, [254, 254, 254, 0, 0, 0]);
        assert!(yuyv(&[0; 3], 2, 1).is_none());
    }
}
