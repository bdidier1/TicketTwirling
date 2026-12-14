//! QR code de l'adresse à scanner avec un téléphone (PNG en data URI),
//! même apparence que l'ancien serveur : correction M, 10 px par module,
//! marge de 4 modules.

use base64::Engine;
use qrcode::{Color, EcLevel, QrCode};

pub fn png_data_uri(text: &str) -> String {
    let Ok(code) = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M) else {
        return String::new();
    };
    let modules = code.width();
    let colors = code.to_colors();
    let (box_size, border) = (10usize, 4usize);
    let size = (modules + 2 * border) * box_size;
    let mut px = vec![255u8; size * size];
    for my in 0..modules {
        for mx in 0..modules {
            if colors[my * modules + mx] == Color::Dark {
                for dy in 0..box_size {
                    let row = (my + border) * box_size + dy;
                    let start = row * size + (mx + border) * box_size;
                    px[start..start + box_size].fill(0);
                }
            }
        }
    }
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new_with_quality(
        &mut png,
        image::codecs::png::CompressionType::Best,
        image::codecs::png::FilterType::Adaptive,
    );
    use image::ImageEncoder;
    if encoder
        .write_image(&px, size as u32, size as u32, image::ExtendedColorType::L8)
        .is_err()
    {
        return String::new();
    }
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}
