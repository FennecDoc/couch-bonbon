//! Small OS-specific helpers.

/// Let the launcher that started this game take the foreground again (Windows only).
///
/// Windows only lets a process bring its window to the front if the foreground process
/// allows it. A game calls this when it exits (and from the panic hook), so the launcher's
/// focus request succeeds and its controllers work again. Does nothing elsewhere or when
/// the game wasn't started by a launcher.
pub fn allow_launcher_foreground(launcher_pid: Option<u32>) {
    let Some(pid) = launcher_pid else { return };
    #[cfg(windows)]
    win::allow_set_foreground_window(pid);
    #[cfg(not(windows))]
    let _ = pid;
}

/// Stop Windows from showing "program has stopped working" or "insert a disk" dialogs for
/// this process: a game started by the launcher must exit so the launcher can show its
/// notice, not sit behind a dialog the controller can't close. Does nothing elsewhere.
pub fn suppress_crash_dialogs() {
    #[cfg(windows)]
    win::suppress_crash_dialogs();
}

/// Show a blocking error message box (Windows only; elsewhere the console has the error).
/// Only for programs the user started themselves: never for a game the launcher started.
pub fn show_error_box(title: &str, message: &str) {
    #[cfg(windows)]
    win::message_box(title, message);
    #[cfg(not(windows))]
    let _ = (title, message);
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    pub fn suppress_crash_dialogs() {
        use windows_sys::Win32::System::Diagnostics::Debug::{
            SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX, SetErrorMode,
        };
        // SAFETY: plain Win32 call taking flags by value.
        unsafe {
            SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
        }
    }

    pub fn message_box(title: &str, message: &str) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW,
        };
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (t, m) = (wide(title), wide(message));
        // SAFETY: both pointers are valid NUL-terminated UTF-16 buffers that outlive the call;
        // a null owner window is allowed.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                m.as_ptr(),
                t.as_ptr(),
                MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST,
            );
        }
    }

    pub fn allow_set_foreground_window(pid: u32) {
        // SAFETY: plain Win32 call taking a process id by value; no pointers involved.
        let ok = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid) };
        if ok == 0 {
            bevy::log::debug!("AllowSetForegroundWindow({pid}) was refused");
        }
    }
}
