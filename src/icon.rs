// Ikon RustCMD digambar dengan kode: `>_` hijau di atas kotak gelap.
// Dipakai oleh jendela dan oleh build.rs untuk ikon file EXE.

pub fn rgba(size: u32) -> Vec<u8> {
    const SUB: u32 = 4; // haluskan tepinya
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0.0f32; 4];
            for s in 0..SUB * SUB {
                let u = (x as f32 + ((s % SUB) as f32 + 0.5) / SUB as f32) / size as f32;
                let v = (y as f32 + ((s / SUB) as f32 + 0.5) / SUB as f32) / size as f32;
                if let Some([r, g, b]) = shade(u, v) {
                    sum[0] += r;
                    sum[1] += g;
                    sum[2] += b;
                    sum[3] += 1.0;
                }
            }
            let hits = sum[3].max(1.0);
            out.extend(sum[..3].iter().map(|c| (c / hits) as u8));
            out.push((sum[3] * 255.0 / (SUB * SUB) as f32) as u8);
        }
    }
    out
}

/// Warna di titik (u, v) antara 0 dan 1. `None` berarti tembus pandang.
fn shade(u: f32, v: f32) -> Option<[f32; 3]> {
    let corner = |half: f32, radius: f32| {
        let dx = ((u - 0.5).abs() - (half - radius)).max(0.0);
        let dy = ((v - 0.5).abs() - (half - radius)).max(0.0);
        dx.hypot(dy) <= radius
    };
    if !corner(0.48, 0.14) {
        return None;
    }
    let near = |ax: f32, ay: f32, bx: f32, by: f32, width: f32| {
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((u - ax) * dx + (v - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (u - ax - t * dx).hypot(v - ay - t * dy) <= width
    };
    let green = [43.0, 255.0, 98.0];
    if near(0.24, 0.30, 0.44, 0.50, 0.055) || near(0.44, 0.50, 0.24, 0.70, 0.055) || near(0.54, 0.70, 0.76, 0.70, 0.055) {
        return Some(green);
    }
    if !corner(0.44, 0.10) {
        return Some([20.0, 122.0, 52.0]);
    }
    Some([5.0, 18.0, 9.0])
}
