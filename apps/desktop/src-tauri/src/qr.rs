//! Reads the text of a QR code from an image (a PNG file or a screenshot on the clipboard), so a
//! one-time code can be set up from the QR code a site shows. Nothing here touches the database.

use image::{DynamicImage, RgbaImage};

/// The text of the first QR code found in `img`.
pub fn read(img: DynamicImage) -> Result<String, String> {
    let mut prepared = rqrr::PreparedImage::prepare(img.to_luma8());
    prepared
        .detect_grids()
        .into_iter()
        .find_map(|grid| grid.decode().ok().map(|(_, text)| text))
        .ok_or_else(|| "No QR code found in the image.".to_string())
}

pub fn read_file(path: &str) -> Result<String, String> {
    let img = image::open(path).map_err(|_| "This is not an image Oxkey can read (PNG).".to_string())?;
    read(img)
}

/// Reads the image on the clipboard (a pasted screenshot).
pub fn read_clipboard() -> Result<String, String> {
    let data = arboard::Clipboard::new()
        .and_then(|mut c| c.get_image())
        .map_err(|_| "There is no image on the clipboard.".to_string())?;
    let rgba = RgbaImage::from_raw(data.width as u32, data.height as u32, data.bytes.into_owned())
        .ok_or("The clipboard image is damaged.")?;
    read(DynamicImage::ImageRgba8(rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    const URI: &str = "otpauth://totp/Site:me?secret=JBSWY3DPEHPK3PXP&issuer=Site";

    fn qr_image() -> DynamicImage {
        let code = qrcode::QrCode::new(URI.as_bytes()).unwrap();
        DynamicImage::ImageLuma8(code.render::<image::Luma<u8>>().module_dimensions(6, 6).build())
    }

    #[test]
    fn reads_a_qr_code_from_an_image() {
        assert_eq!(read(qr_image()).unwrap(), URI);
    }

    #[test]
    fn reads_a_qr_code_from_a_png_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qr.png");
        qr_image().save(&path).unwrap();
        assert_eq!(read_file(path.to_str().unwrap()).unwrap(), URI);
    }

    #[test]
    fn an_image_without_a_code_says_so() {
        let blank = DynamicImage::new_luma8(200, 200);
        assert!(read(blank).unwrap_err().contains("No QR code"));
        assert!(read_file("/no/such/file.png").is_err());
    }
}
