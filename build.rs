//! Pasang ikon dan keterangan versi di RustCMD.exe.

#[path = "src/icon.rs"]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let file = dir.join("rustcmd.ico");
    std::fs::write(&file, ico(&[16, 24, 32, 48, 64])).expect("menulis ikon");
    let mut res = winresource::WindowsResource::new();
    res.set_icon(&file.to_string_lossy()).set("ProductName", "RustCMD").set("FileDescription", "RustCMD");
    // Hanya versi rilis yang meminta hak administrator; tanpa ini `cargo test`
    // dan `cargo run` gagal dengan galat 740.
    if std::env::var("PROFILE").is_ok_and(|p| p == "release") {
        res.set_manifest(ADMIN);
    }
    res.compile().expect("memasang ikon");
}

const ADMIN: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>"#;

/// File .ico berisi gambar 32-bit untuk setiap ukuran.
fn ico(sizes: &[u32]) -> Vec<u8> {
    let mut head = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut body = Vec::new();
    let start = 6 + 16 * sizes.len();
    for &n in sizes {
        let mask = (n.div_ceil(32) * 4 * n) as usize;
        let length = 40 + (n * n * 4) as usize + mask;
        head.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        head.extend((length as u32).to_le_bytes());
        head.extend(((start + body.len()) as u32).to_le_bytes());
        for v in [40, n, n * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            body.extend(v.to_le_bytes());
        }
        let rgba = icon::rgba(n);
        for row in rgba.chunks((n * 4) as usize).rev() {
            for p in row.chunks(4) {
                body.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        body.extend(std::iter::repeat_n(0u8, mask));
    }
    head.extend(body);
    head
}
