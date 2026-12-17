//! Windows administrator elevation check, self-elevation, and elevated child process launch.
//!
//! Elevation flow concept adapted from Grasscutters/Cultivation (`src-tauri/src/admin.rs`, Apache-2.0),
//! implemented directly via Win32 APIs (`GetTokenInformation` / `ShellExecuteExW`) without spawning PowerShell.

use std::path::Path;

pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        use std::mem::{size_of, zeroed};
        use std::ptr;
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::Security::{
            GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        unsafe {
            let mut token: HANDLE = ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation: TOKEN_ELEVATION = zeroed();
            let mut ret_len: u32 = 0;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut elevation as *mut _ as *mut _,
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            );
            CloseHandle(token);
            ok != 0 && elevation.TokenIsElevated != 0
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn reopen_self_as_admin() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::mem::{size_of, zeroed};
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SHELLEXECUTEINFOW};

        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let verb: Vec<u16> = OsStr::new("runas").encode_wide().chain(Some(0)).collect();
        let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();

        let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.nShow = 1; // SW_SHOWNORMAL

        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok == 0 {
            return Err("UAC elevation was cancelled or failed.".to_string());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Administrator elevation is only supported on Windows.".to_string())
    }
}

#[cfg(windows)]
pub struct ElevatedProcessHandle {
    handle: isize,
    pid: u32,
}

#[cfg(windows)]
impl ElevatedProcessHandle {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn has_exited(&self) -> bool {
        use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        let state = unsafe { WaitForSingleObject(self.handle as _, 0) };
        state == WAIT_OBJECT_0
    }
}

#[cfg(windows)]
impl Drop for ElevatedProcessHandle {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        if self.handle != 0 {
            unsafe {
                CloseHandle(self.handle as _);
            }
            self.handle = 0;
        }
    }
}

#[cfg(windows)]
pub fn spawn_elevated_executable(exe_path: &Path) -> Result<ElevatedProcessHandle, String> {
    use std::ffi::OsStr;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Threading::GetProcessId;
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };

    let verb: Vec<u16> = OsStr::new("runas").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> = exe_path.as_os_str().encode_wide().chain(Some(0)).collect();
    let dir_wide: Option<Vec<u16>> = exe_path
        .parent()
        .map(|p| p.as_os_str().encode_wide().chain(Some(0)).collect());

    let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    if let Some(ref dir) = dir_wide {
        info.lpDirectory = dir.as_ptr();
    }
    info.nShow = 1; // SW_SHOWNORMAL

    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 || info.hProcess.is_null() {
        return Err(
            "Administrator approval (UAC) was cancelled or failed while launching the game."
                .to_string(),
        );
    }

    let pid = unsafe { GetProcessId(info.hProcess) };
    Ok(ElevatedProcessHandle {
        handle: info.hProcess as isize,
        pid,
    })
}

#[cfg(not(windows))]
pub struct ElevatedProcessHandle;

#[cfg(not(windows))]
impl ElevatedProcessHandle {
    pub fn pid(&self) -> u32 {
        0
    }
    pub fn has_exited(&self) -> bool {
        true
    }
}

#[cfg(not(windows))]
pub fn spawn_elevated_executable(_exe_path: &Path) -> Result<ElevatedProcessHandle, String> {
    Err("Elevated launch is only supported on Windows.".to_string())
}
