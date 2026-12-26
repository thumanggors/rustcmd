//! Menempel gambar: gambarnya disimpan sebagai PNG, lalu alamat filenya
//! diketikkan. Agent AI dan program lain membaca gambar dari alamat itu.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, ColorImage, Context, Id, TextureHandle, vec2};

use crate::win;

pub fn save_png(file: &Path, image: &ColorImage) -> Result<(), Box<dyn Error>> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let out = std::io::BufWriter::new(std::fs::File::create(file)?);
    let [width, height] = image.resolution();
    let mut png = png::Encoder::new(out, width as u32, height as u32);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.set_compression(png::Compression::Fast);
    let bytes: Vec<u8> = image.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
    png.write_header()?.write_image_data(&bytes)?;
    Ok(())
}

/// Simpan gambar dari papan klip di folder sementara Windows.
pub fn save_pasted(image: &ColorImage) -> Result<PathBuf, Box<dyn Error>> {
    let t = win::now();
    let stamp = format!(
        "gambar-{}{:02}{:02}-{:02}{:02}{:02}-{:03}.png",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    );
    let file = std::env::temp_dir().join("RustCMD").join(stamp);
    save_png(&file, image)?;
    Ok(file)
}

/// Alamat file siap ketik; memakai tanda kutip jika perlu.
pub fn typed(files: &[PathBuf]) -> String {
    let one = |p: &PathBuf| {
        let s = p.display().to_string();
        if s.contains([' ', '&', '(', ')', '^', ';', ',', '=', '%']) { format!("\"{s}\"") } else { s }
    };
    files.iter().map(one).collect::<Vec<_>>().join(" ")
}

/// Pratinjau kecil yang muncul sebentar setelah gambar ditempel.
pub struct Toast {
    picture: Option<TextureHandle>,
    text: String,
    until: Instant,
}

impl Toast {
    pub fn picture(ctx: &Context, image: &ColorImage) -> Toast {
        let [w, h] = image.resolution();
        let small = shrink(image, 200, 120);
        Toast {
            picture: Some(ctx.load_texture("tempelan", small, egui::TextureOptions::LINEAR)),
            text: format!("Gambar ditempel ({w} x {h})"),
            until: Instant::now() + Duration::from_secs(4),
        }
    }

    pub fn message(text: String) -> Toast {
        Toast { picture: None, text, until: Instant::now() + Duration::from_secs(6) }
    }

    /// Mengembalikan `false` jika waktunya sudah habis.
    pub fn show(&self, ctx: &Context) -> bool {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        egui::Area::new(Id::unique("pratinjau"))
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-24.0, -44.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::window(ui.style()).show(ui, |ui| {
                    ui.set_max_width(320.0);
                    if let Some(p) = &self.picture {
                        ui.image((p.id(), p.resolution_vec2()));
                    }
                    ui.label(&self.text);
                });
            });
        ctx.request_repaint_after(left);
        true
    }
}

/// Kecilkan tanpa mengubah perbandingan sisi; setiap titik dirata-rata.
fn shrink(image: &ColorImage, max_w: usize, max_h: usize) -> ColorImage {
    let [w, h] = image.resolution();
    let scale = (max_w as f32 / w as f32).min(max_h as f32 / h as f32).min(1.0);
    let nw = ((w as f32 * scale) as usize).max(1);
    let nh = ((h as f32 * scale) as usize).max(1);
    let px = image.pixels();
    let mut out = Vec::with_capacity(nw * nh);
    for y in 0..nh {
        for x in 0..nw {
            let (x0, y0) = (x * w / nw, y * h / nh);
            let (x1, y1) = (((x + 1) * w / nw).max(x0 + 1), ((y + 1) * h / nh).max(y0 + 1));
            let (mut sum, mut n) = ([0usize; 4], 0);
            // Paling banyak 4 x 4 contoh per titik, cukup halus dan tetap cepat.
            for sy in (y0..y1).step_by(((y1 - y0) / 4).max(1)) {
                for sx in (x0..x1).step_by(((x1 - x0) / 4).max(1)) {
                    let c = px[sy * w + sx].to_array();
                    (0..4).for_each(|i| sum[i] += c[i] as usize);
                    n += 1;
                }
            }
            let [r, g, b, a] = sum.map(|s| (s / n) as u8);
            out.push(Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    ColorImage::new([nw, nh], out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alamat_dengan_spasi_diberi_kutip() {
        let files = [PathBuf::from(r"C:\a.png"), PathBuf::from(r"C:\foto saya\b.png")];
        assert_eq!(typed(&files), "C:\\a.png \"C:\\foto saya\\b.png\"");
    }

    #[test]
    fn pratinjau_menjaga_perbandingan() {
        let big = ColorImage::filled([1920, 1080], Color32::RED);
        let small = shrink(&big, 200, 120);
        assert_eq!(small.resolution(), [200, 112]);
        assert_eq!(small.pixels()[0], Color32::RED);
        assert_eq!(shrink(&ColorImage::filled([5000, 1], Color32::RED), 200, 120).resolution(), [200, 1]);
        assert_eq!(shrink(&ColorImage::filled([3, 2], Color32::RED), 200, 120).resolution(), [3, 2]);
    }

    #[test]
    fn png_tersimpan_utuh() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.png");
        let pixels = vec![Color32::RED, Color32::GREEN, Color32::BLUE, Color32::WHITE];
        save_png(&file, &ColorImage::new([2, 2], pixels)).unwrap();
        let mut reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap())).read_info().unwrap();
        let mut buf = vec![0; 16];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (2, 2));
        assert_eq!(&buf[..8], &[255, 0, 0, 255, 0, 255, 0, 255]);
    }
}
