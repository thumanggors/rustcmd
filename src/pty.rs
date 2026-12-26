//! Konsol semu Windows (ConPTY), supaya program interaktif seperti python,
//! git log, atau vim berjalan persis seperti di jendela konsol biasa.

use std::fs::File;
use std::io::{self, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::{Arc, Mutex};

use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Console::{
    COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole,
};
use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList,
    LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION,
    ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute,
    WaitForSingleObject,
};

use crate::program::Launch;
use crate::shell::Shell;
use crate::win::{Job, wide};

pub struct Pty {
    console: Mutex<Option<HPCON>>,
    input: Mutex<File>,
    job: Job,
    process: OwnedHandle,
}

fn size(cols: usize, rows: usize) -> COORD {
    COORD { X: cols.clamp(2, 1000) as i16, Y: rows.clamp(2, 1000) as i16 }
}

impl Pty {
    /// Mulai program. Hasil kedua adalah aliran keluarannya.
    pub fn start(launch: &Launch, shell: &Shell, cols: usize, rows: usize) -> io::Result<(Arc<Pty>, File)> {
        let (in_read, in_write) = io::pipe()?;
        let (out_read, out_write) = io::pipe()?;
        let mut console: HPCON = 0 as _;
        let hr = unsafe {
            CreatePseudoConsole(
                size(cols, rows),
                in_read.as_raw_handle() as HANDLE,
                out_write.as_raw_handle() as HANDLE,
                0,
                &mut console,
            )
        };
        if hr != 0 {
            return Err(io::Error::from_raw_os_error(hr & 0xFFFF));
        }
        // Konsol semu sudah memegang salinannya sendiri.
        drop((in_read, out_write));
        match spawn(launch, shell, console) {
            Ok((process, job)) => {
                let pty = Pty {
                    console: Mutex::new(Some(console)),
                    input: Mutex::new(File::from(OwnedHandle::from(in_write))),
                    job,
                    process,
                };
                Ok((Arc::new(pty), File::from(OwnedHandle::from(out_read))))
            }
            Err(e) => {
                drop(out_read);
                unsafe { ClosePseudoConsole(console) };
                Err(e)
            }
        }
    }

    pub fn send(&self, text: &str) {
        if let Ok(mut f) = self.input.lock() {
            let _ = f.write_all(text.as_bytes());
        }
    }

    pub fn resize(&self, cols: usize, rows: usize) {
        if let Ok(guard) = self.console.lock()
            && let Some(c) = *guard
        {
            unsafe { ResizePseudoConsole(c, size(cols, rows)) };
        }
    }

    pub fn kill(&self) {
        self.job.kill();
    }

    pub fn wait(&self) -> i32 {
        let h = self.process.as_raw_handle() as HANDLE;
        let mut code = 1u32;
        unsafe {
            if WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 {
                GetExitCodeProcess(h, &mut code);
            }
        }
        code as i32
    }

    /// Tutup konsol. Sisa keluaran masih bisa dibaca sampai habis.
    pub fn close(&self) {
        let console = self.console.lock().ok().and_then(|mut c| c.take());
        if let Some(c) = console {
            unsafe { ClosePseudoConsole(c) };
        }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        self.close();
    }
}

fn spawn(launch: &Launch, shell: &Shell, console: HPCON) -> io::Result<(OwnedHandle, Job)> {
    let job = Job::new()?;
    let program = launch.program(shell);
    let mut command = wide(format!("\"{}\" {}", program.display(), launch.arguments()));
    let mut env: Vec<u16> = Vec::new();
    for (k, v) in shell.vars() {
        env.extend(wide(format!("{k}={v}")));
    }
    env.extend([0, 0]);

    unsafe {
        let mut bytes = 0;
        InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut bytes);
        let mut store = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        let list = store.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        if InitializeProcThreadAttributeList(list, 1, 0, &mut bytes) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut info: STARTUPINFOEXW = std::mem::zeroed();
        info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // Tanpa ini program bisa mewarisi keluaran milik RustCMD, bukan konsolnya.
        info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        info.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
        info.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
        info.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
        info.lpAttributeList = list;
        let mut process: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            console as *const _,
            size_of::<HPCON>(),
            std::ptr::null_mut(),
            std::ptr::null(),
        ) != 0
            && CreateProcessW(
                wide(&program).as_ptr(),
                command.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED,
                env.as_ptr().cast(),
                wide(&shell.cwd).as_ptr(),
                &info.StartupInfo,
                &mut process,
            ) != 0;
        let error = io::Error::last_os_error();
        DeleteProcThreadAttributeList(list);
        if !ok {
            return Err(error);
        }
        let handle = OwnedHandle::from_raw_handle(process.hProcess as _);
        let thread = OwnedHandle::from_raw_handle(process.hThread as _);
        let _ = job.add(process.hProcess);
        ResumeThread(thread.as_raw_handle() as HANDLE);
        Ok((handle, job))
    }
}
