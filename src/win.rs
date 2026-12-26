//! Pembungkus tipis untuk fungsi Windows yang tidak ada di pustaka standar Rust.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Component, Path, PathBuf};

use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::{FILETIME, HANDLE, INVALID_HANDLE_VALUE, SYSTEMTIME};
use windows_sys::Win32::Globalization::{GetOEMCP, MultiByteToWideChar};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Storage::FileSystem::{
    FindClose, FindFirstFileW, GetDiskFreeSpaceExW, GetVolumeInformationW, MOVEFILE_COPY_ALLOWED,
    MOVEFILE_REPLACE_EXISTING, MoveFileExW, WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, OSVERSIONINFOW};
use windows_sys::Win32::System::SystemInformation::SetLocalTime;
use windows_sys::Win32::System::Time::{
    FileTimeToSystemTime, GetTimeZoneInformation, SystemTimeToTzSpecificLocalTime, TIME_ZONE_INFORMATION,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
};
use windows_sys::Win32::UI::Shell::{DragQueryFileW, ShellExecuteW};

pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Pesan galat dalam bahasa Indonesia.
pub fn explain(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(2) => return "file tidak ditemukan".into(),
        Some(3 | 53 | 67) => return "folder tidak ditemukan".into(),
        Some(5) => return "akses ditolak".into(),
        Some(15 | 21) => return "drive tidak tersedia".into(),
        Some(19) => return "media ini hanya bisa dibaca".into(),
        Some(32 | 33) => return "sedang dipakai program lain".into(),
        Some(39 | 112) => return "ruang disk tidak cukup".into(),
        Some(80 | 183) => return "nama itu sudah dipakai".into(),
        Some(123 | 161) => return "nama file atau folder tidak sah".into(),
        Some(145) => return "folder tidak kosong".into(),
        Some(193 | 216) => return "file ini bukan program yang cocok untuk Windows ini".into(),
        Some(267) => return "bukan folder".into(),
        Some(740) => return "program ini perlu dijalankan sebagai administrator".into(),
        Some(1314) => return "perlu hak administrator".into(),
        _ => {}
    }
    match e.kind() {
        io::ErrorKind::NotFound => "file atau folder tidak ditemukan".into(),
        io::ErrorKind::PermissionDenied => "akses ditolak".into(),
        io::ErrorKind::AlreadyExists => "nama itu sudah dipakai".into(),
        _ => e.to_string(),
    }
}

/// Betulkan huruf besar-kecil sebuah path sesuai nama aslinya di disk.
pub fn true_case(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Prefix(p) => out.push(p.as_os_str().to_string_lossy().to_uppercase()),
            Component::Normal(name) => {
                let probe = wide(out.join(name));
                let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
                let h = unsafe { FindFirstFileW(probe.as_ptr(), &mut data) };
                if h == INVALID_HANDLE_VALUE {
                    out.push(name);
                } else {
                    unsafe { FindClose(h) };
                    let end = data.cFileName.iter().position(|&c| c == 0).unwrap_or(0);
                    out.push(std::ffi::OsString::from_wide(&data.cFileName[..end]));
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub fn move_file(from: &Path, to: &Path, replace: bool) -> io::Result<()> {
    let flags = MOVEFILE_COPY_ALLOWED | if replace { MOVEFILE_REPLACE_EXISTING } else { 0 };
    check(unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), flags) })
}

/// Program yang membuka RustCMD bisa mewariskan sikap "abaikan Ctrl+C", dan
/// sikap itu akan menurun ke setiap program yang dijalankan. Kembalikan ke biasa.
pub fn accept_ctrl_c() {
    unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 0) };
}

pub fn now() -> SYSTEMTIME {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    t
}

/// Singkatan zona waktu: WIB, WITA, WIT, atau selisihnya dari UTC.
pub fn zone() -> String {
    let mut z: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    let kind = unsafe { GetTimeZoneInformation(&mut z) };
    let extra = if kind == 2 { z.DaylightBias } else { z.StandardBias };
    match -(z.Bias + extra) {
        420 => "WIB".into(),
        480 => "WITA".into(),
        540 => "WIT".into(),
        m => format!("UTC{}{}:{:02}", if m < 0 { '-' } else { '+' }, m.abs() / 60, m.abs() % 60),
    }
}

pub fn set_now(t: &SYSTEMTIME) -> io::Result<()> {
    check(unsafe { SetLocalTime(t) })
}

/// Waktu file Windows (100 ns sejak 1601) menjadi waktu setempat.
pub fn local_time(filetime: u64) -> SYSTEMTIME {
    let ft = FILETIME {
        dwLowDateTime: filetime as u32,
        dwHighDateTime: (filetime >> 32) as u32,
    };
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        FileTimeToSystemTime(&ft, &mut utc);
        SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local);
        local
    }
}

/// Nama dan nomor seri sebuah drive, misalnya untuk `C:\`.
pub fn volume(root: &Path) -> Option<(String, u32)> {
    let mut name = [0u16; 261];
    let mut serial = 0;
    let ok = unsafe {
        GetVolumeInformationW(
            wide(root).as_ptr(),
            name.as_mut_ptr(),
            name.len() as u32,
            &mut serial,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    (ok != 0).then(|| (from_wide(&name), serial))
}

pub fn free_bytes(dir: &Path) -> Option<u64> {
    let mut free = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide(dir).as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

pub fn os_version() -> String {
    let mut v: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    v.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
    unsafe { RtlGetVersion(&mut v) };
    format!("{}.{}.{}", v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber)
}

/// Baca byte memakai halaman kode lama yang dipakai program konsol.
pub fn decode_oem(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let mut buf = vec![0u16; bytes.len() * 2];
    let n = unsafe {
        MultiByteToWideChar(
            GetOEMCP(),
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            buf.as_mut_ptr(),
            buf.len() as i32,
        )
    };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Buka dokumen dengan program bawaannya.
pub fn open_document(path: &Path, args: &str, cwd: &Path) -> io::Result<()> {
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("open").as_ptr(),
            wide(path).as_ptr(),
            wide(args).as_ptr(),
            wide(cwd).as_ptr(),
            1,
        )
    } as usize;
    match r {
        33.. => Ok(()),
        31 | 27 => Err(io::Error::other("tidak ada program yang bisa membuka file ini")),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

/// File yang disalin di Explorer (Ctrl+C pada file), jika ada.
pub fn clipboard_files() -> Vec<PathBuf> {
    const CF_HDROP: u32 = 15;
    let mut files = Vec::new();
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP) == 0 || OpenClipboard(std::ptr::null_mut()) == 0 {
            return files;
        }
        let drop = GetClipboardData(CF_HDROP);
        if !drop.is_null() {
            for i in 0..DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0) {
                let length = DragQueryFileW(drop, i, std::ptr::null_mut(), 0);
                let mut buf = vec![0u16; length as usize + 1];
                DragQueryFileW(drop, i, buf.as_mut_ptr(), buf.len() as u32);
                files.push(PathBuf::from(from_wide(&buf)));
            }
        }
        CloseClipboard();
    }
    files
}

/// Sekelompok proses yang bisa dihentikan sekaligus.
pub struct Job(OwnedHandle);

impl Job {
    pub fn new() -> io::Result<Job> {
        let h = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if h.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Job(unsafe { OwnedHandle::from_raw_handle(h) }))
    }

    pub fn add(&self, process: HANDLE) -> io::Result<()> {
        check(unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), process) })
    }

    pub fn kill(&self) {
        // 0xC000013A: kode yang sama dengan program yang dihentikan Ctrl+C.
        unsafe { TerminateJobObject(self.0.as_raw_handle(), 0xC000013A) };
    }
}

/// Sudut membulat dan tepi berwarna tema (Windows 11; versi lama mengabaikannya).
pub fn style_window(hwnd: isize, border: [u8; 3]) {
    let edge = border[0] as u32 | (border[1] as u32) << 8 | (border[2] as u32) << 16;
    // DWMWA_WINDOW_CORNER_PREFERENCE = 33 (2: bulat), DWMWA_BORDER_COLOR = 34
    for (attr, value) in [(33, 2), (34, edge)] {
        unsafe {
            DwmSetWindowAttribute(hwnd as _, attr, (&raw const value).cast(), 4);
        }
    }
}
