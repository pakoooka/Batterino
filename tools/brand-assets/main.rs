#[path = "../../src/brand_mark.rs"]
mod brand_mark;

use std::{error::Error, fs, path::Path};

fn render(n: usize) -> Vec<u8> {
    let mut image = Vec::with_capacity(n * n * 4);
    let scale = 256. / n as f64;
    for y in 0..n {
        for x in 0..n {
            let (mut green, mut dark) = (0u32, 0u32);
            for row in 0..8 {
                for col in 0..8 {
                    match brand_mark::sample(
                        (x as f64 + (col as f64 + 0.5) / 8.) * scale,
                        (y as f64 + (row as f64 + 0.5) / 8.) * scale,
                    ) {
                        Some(true) => green += 1,
                        Some(false) => dark += 1,
                        None => {}
                    }
                }
            }
            let count = green + dark;
            for channel in [0x00, 0xe8, 0x4a] {
                image.push(if count == 0 { 0 } else {
                    ((channel * green + 0x18 * dark + count / 2) / count) as u8
                });
            }
            image.push(((255 * count + 32) / 64) as u8);
        }
    }
    image
}

fn encode_png(size: usize, rgba: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, size as u32, size as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Best);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(bytes)
}

fn encode_ico(images: &[(usize, Vec<u8>)]) -> Vec<u8> {
    let mut ico = vec![0, 0, 1, 0];
    ico.extend((images.len() as u16).to_le_bytes());
    let mut offset = (6 + images.len() * 16) as u32;
    for (size, png) in images {
        // ICO stores 256 as zero and uses 32-bit RGBA PNG entries.
        ico.extend([*size as u8, *size as u8, 0, 0]);
        ico.extend(1u16.to_le_bytes());
        ico.extend(32u16.to_le_bytes());
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in images {
        ico.extend_from_slice(png);
    }
    ico
}

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let images = [16, 24, 32, 48, 64, 128, 256]
        .into_iter()
        .map(|size| Ok((size, encode_png(size, &render(size))?)))
        .collect::<Result<Vec<_>, png::EncodingError>>()?;
    let docs = root.join("docs/assets");
    fs::create_dir_all(&docs)?;
    fs::write(root.join("battery.ico"), encode_ico(&images))?;
    fs::write(docs.join("logo.png"), &images.last().unwrap().1)?;
    Ok(())
}