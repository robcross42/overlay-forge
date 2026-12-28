use crate::InventoryError;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{
    codecs::jpeg::JpegEncoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits,
};
use std::io::Cursor;

const MAX_UPLOAD: usize = 1024 * 1024;

pub fn prepare(source: &str) -> Result<Vec<u8>, InventoryError> {
    let invalid = || {
        InventoryError::Invalid(
            "Choose a valid JPEG, PNG or WebP screenshot up to 1 MiB and 25 megapixels.",
        )
    };
    if source.len() > MAX_UPLOAD.div_ceil(3) * 4 {
        return Err(invalid());
    }
    let bytes = STANDARD.decode(source).map_err(|_| invalid())?;
    if bytes.len() > MAX_UPLOAD {
        return Err(invalid());
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| invalid())?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
    ) {
        return Err(invalid());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(10_000);
    limits.max_image_height = Some(10_000);
    limits.max_alloc = Some(121024 * 1024);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().map_err(|_| invalid())?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > 25_000_000 {
        return Err(invalid());
    }
    limits
        .reserve(decoder.total_bytes())
        .map_err(|_| invalid())?;
    decoder.set_limits(limits).map_err(|_| invalid())?;
    let orientation = decoder.orientation().map_err(|_| invalid())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| invalid())?;
    image.apply_orientation(orientation);
    let photo = image.resize(1600, 1600, image::imageops::FilterType::Triangle);
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode_image(&photo.to_rgb8())
        .map_err(|_| invalid())?;
    Ok(jpeg)
}
