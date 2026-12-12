//! Screen checks after openQA: a needle is a region of the screen and the picture expected there.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::Path;
use std::str::FromStr;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Region {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl FromStr for Region {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self> {
        let numbers = text
            .split(',')
            .map(|number| number.trim().parse().context("expected x,y,width,height"))
            .collect::<Result<Vec<usize>>>()?;
        let [x, y, width, height] = numbers[..] else {
            bail!("expected x,y,width,height");
        };
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }
}

/// 8-bit RGB, three bytes per pixel.
#[derive(Debug, PartialEq)]
pub struct Picture {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

impl Picture {
    pub fn load(path: &Path) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("open {}", path.display()))?;
        Self::decode(file).with_context(|| format!("read {}", path.display()))
    }

    fn decode(file: File) -> Result<Self> {
        let mut decoder = png::Decoder::new(BufReader::new(file));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let mut data = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut data)?;
        data.truncate(info.buffer_size());
        let rgb = match info.color_type {
            png::ColorType::Rgb => data,
            png::ColorType::Rgba => data
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect(),
            other => bail!("unsupported colour type {other:?}"),
        };
        Ok(Self {
            width: info.width as usize,
            height: info.height as usize,
            rgb,
        })
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let file = File::create(path).with_context(|| format!("create {}", path.display()))?;
        let mut encoder = png::Encoder::new(
            BufWriter::new(file),
            u32::try_from(self.width)?,
            u32::try_from(self.height)?,
        );
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&self.rgb)?;
        Ok(())
    }

    pub fn crop(&self, region: Region) -> Result<Self> {
        let Region {
            x,
            y,
            width,
            height,
        } = region;
        ensure!(
            width > 0 && height > 0 && x + width <= self.width && y + height <= self.height,
            "region {x},{y},{width},{height} is outside the {}x{} picture",
            self.width,
            self.height
        );
        let rgb = (y..y + height)
            .flat_map(|row| {
                let start = (row * self.width + x) * 3;
                &self.rgb[start..start + width * 3]
            })
            .copied()
            .collect();
        Ok(Self { width, height, rgb })
    }

    /// Share of pixels, 0 to 1, with a channel more than `tolerance` away. Sizes must be equal.
    fn difference(&self, other: &Self, tolerance: u8) -> f64 {
        let different = self
            .rgb
            .chunks_exact(3)
            .zip(other.rgb.chunks_exact(3))
            .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > tolerance))
            .count();
        different as f64 / (self.width * self.height) as f64
    }
}

#[derive(Debug)]
pub struct Needle {
    name: String,
    region: Region,
    tolerance: u8,
    max_difference: f64,
    picture: Picture,
}

/// Reads needles.toml and the pictures `<name>.png` next to it.
pub fn load(dir: &Path) -> Result<Vec<Needle>> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct List {
        needle: Vec<Definition>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Definition {
        name: String,
        region: String,
        /// Largest difference of a colour channel that still counts as the same pixel.
        tolerance: u8,
        /// Share of pixels, 0 to 1, that may differ.
        max_difference: f64,
    }

    let path = dir.join("needles.toml");
    let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let list: List = toml::from_str(&text).with_context(|| format!("{}", path.display()))?;
    ensure!(!list.needle.is_empty(), "{} has no needles", path.display());
    list.needle
        .into_iter()
        .map(|definition| {
            let region: Region = definition
                .region
                .parse()
                .with_context(|| format!("needle {}", definition.name))?;
            let picture = Picture::load(&dir.join(format!("{}.png", definition.name)))?;
            ensure!(
                (picture.width, picture.height) == (region.width, region.height),
                "needle {}: the picture is {}x{}, the region {}x{}",
                definition.name,
                picture.width,
                picture.height,
                region.width,
                region.height
            );
            Ok(Needle {
                name: definition.name,
                region,
                tolerance: definition.tolerance,
                max_difference: definition.max_difference,
                picture,
            })
        })
        .collect()
}

pub fn check(needles: &[Needle], screen: &Picture) -> Vec<String> {
    needles
        .iter()
        .filter_map(|needle| {
            let name = &needle.name;
            let found = match screen.crop(needle.region) {
                Ok(found) => found,
                Err(error) => return Some(format!("screen: {name}: {error}")),
            };
            let difference = needle.picture.difference(&found, needle.tolerance);
            (difference > needle.max_difference).then(|| {
                format!(
                    "screen: {name} differs in {:.1}% of its pixels, the limit is {:.1}%",
                    difference * 100.0,
                    needle.max_difference * 100.0
                )
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 20x10, every pixel different from its neighbours.
    fn screen() -> Picture {
        let rgb = (0..200u8).flat_map(|i| [i, 200 - i, 7]).collect();
        Picture {
            width: 20,
            height: 10,
            rgb,
        }
    }

    fn needles(region: &str, max_difference: f64) -> (tempfile::TempDir, Vec<Needle>) {
        let dir = tempfile::tempdir().unwrap();
        let picture = screen().crop(region.parse().unwrap()).unwrap();
        picture.save(&dir.path().join("dock.png")).unwrap();
        fs::write(
            dir.path().join("needles.toml"),
            format!("[[needle]]\nname = \"dock\"\nregion = \"{region}\"\ntolerance = 8\nmax_difference = {max_difference}\n"),
        )
        .unwrap();
        let needles = load(dir.path()).unwrap();
        (dir, needles)
    }

    #[test]
    fn crop_takes_the_right_pixels() {
        let part = screen().crop("3,2,2,2".parse().unwrap()).unwrap();
        assert_eq!(part.rgb, [43, 157, 7, 44, 156, 7, 63, 137, 7, 64, 136, 7]);
    }

    #[test]
    fn the_shipped_needles_load() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("needles");
        let needles = load(&dir).unwrap();
        assert!(needles.iter().any(|needle| needle.name == "island"));
        // A desktop without dock and Island: only the panel's grey.
        let bare = Picture {
            width: 1280,
            height: 800,
            rgb: vec![17; 1280 * 800 * 3],
        };
        assert_eq!(check(&needles, &bare).len(), needles.len());
    }

    #[test]
    fn same_screen_matches() {
        let (_dir, needles) = needles("5,5,10,4", 0.0);
        assert!(check(&needles, &screen()).is_empty());
    }

    #[test]
    fn counts_only_pixels_beyond_the_tolerance() {
        let (_dir, needles) = needles("0,0,10,1", 0.1);
        let mut changed = screen();
        for pixel in 0..10 {
            changed.rgb[pixel * 3 + 2] += 8;
        }
        assert!(check(&needles, &changed).is_empty());
        changed.rgb[0] = 255;
        assert!(
            check(&needles, &changed).is_empty(),
            "one pixel of ten is allowed"
        );
        changed.rgb[3] = 255;
        assert_eq!(
            check(&needles, &changed),
            ["screen: dock differs in 20.0% of its pixels, the limit is 10.0%"]
        );
    }

    #[test]
    fn a_smaller_screen_fails() {
        let (_dir, needles) = needles("5,5,10,4", 1.0);
        let small = screen().crop("0,0,10,5".parse().unwrap()).unwrap();
        assert_eq!(check(&needles, &small).len(), 1);
    }

    #[test]
    fn rejects_bad_definitions() {
        for region in ["1,2,3", "1,2,3,4,5", "a,2,3,4", "-1,0,2,2"] {
            assert!(region.parse::<Region>().is_err(), "accepted {region}");
        }
        assert!(screen().crop("0,0,0,5".parse().unwrap()).is_err());

        let (dir, _) = needles("5,5,10,4", 0.0);
        let path = dir.path().join("needles.toml");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.replace("10,4", "10,5")).unwrap();
        assert!(
            load(dir.path()).is_err(),
            "picture and region differ in size"
        );
        fs::write(&path, "needle = []\n").unwrap();
        assert!(load(dir.path()).is_err(), "an empty list checks nothing");
    }
}
