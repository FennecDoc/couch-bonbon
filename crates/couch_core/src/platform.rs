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

#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    pub fn allow_set_foreground_window(pid: u32) {
        // SAFETY: plain Win32 call taking a process id by value; no pointers involved.
        let ok = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid) };
        if ok == 0 {
            bevy::log::debug!("AllowSetForegroundWindow({pid}) was refused");
        }
    }
}
