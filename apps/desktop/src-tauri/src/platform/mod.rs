//! The parts that differ per OS. Today: the clipboard. Idle and session lock detection, the
//! capture exclusion and the native messaging host land here too (see the desktop spec).

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::Mutex,
    thread,
    time::Duration,
};

use arboard::Clipboard;

/// Hash of the text we put on the clipboard, so we only clear what is still ours and never keep
/// a second copy of the secret around.
static LAST_COPY: Mutex<Option<u64>> = Mutex::new(None);

/// X11 and Wayland serve the clipboard from the process that owns it: dropping the `Clipboard`
/// right after `set_text` empties it again (the copy button "worked" but pasted nothing). So one
/// instance lives as long as the app.
static CLIPBOARD: Mutex<Option<Clipboard>> = Mutex::new(None);

fn with_clipboard<T>(f: impl FnOnce(&mut Clipboard) -> Result<T, arboard::Error>) -> Result<T, String> {
    let mut held = CLIPBOARD.lock().unwrap_or_else(|e| e.into_inner());
    if held.is_none() {
        *held = Some(Clipboard::new().map_err(|e| e.to_string())?);
    }
    held.as_mut().map_or(Err("no clipboard".into()), |c| f(c).map_err(|e| e.to_string()))
}

fn hash(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// Puts `text` on the clipboard, keeps it out of clipboard history and cloud sync where the OS
/// has those (Windows), and clears it after `clear_after_secs` (0 = never) unless something else was
/// copied meanwhile.
pub fn copy_sensitive(text: &str, clear_after_secs: u64) -> Result<(), String> {
    #[cfg(windows)]
    with_clipboard(|c| {
        use arboard::SetExtWindows;
        c.set().exclude_from_history().exclude_from_cloud().text(text.to_owned())
    })?;
    #[cfg(not(windows))]
    with_clipboard(|c| c.set_text(text.to_owned()))?;

    let mine = hash(text);
    *LAST_COPY.lock().unwrap_or_else(|e| e.into_inner()) = Some(mine);
    if clear_after_secs > 0 {
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(clear_after_secs));
            clear_if_ours(Some(mine));
        });
    }
    Ok(())
}

/// Clears the clipboard if it still holds what `copy_sensitive` put there (`expected` limits that
/// to one specific copy; `None` means the latest one, used when the database locks).
pub fn clear_if_ours(expected: Option<u64>) {
    let mut last = LAST_COPY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mine) = *last else { return };
    if expected.is_some_and(|e| e != mine) {
        return;
    }
    let _ = with_clipboard(|c| {
        if c.get_text().is_ok_and(|t| hash(&t) == mine) {
            c.clear()?;
        }
        Ok(())
    });
    *last = None;
}

/// Seconds since the last keyboard or mouse input system-wide, `None` where the OS offers no
/// source (Linux/Wayland: idle lock stays off there).
#[cfg(windows)]
pub fn idle_seconds() -> Option<u64> {
    use windows_sys::Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `info` is a valid, correctly sized LASTINPUTINFO.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return None;
    }
    // Both are 32-bit tick counts; wrapping_sub survives the 49-day rollover.
    Some(unsafe { GetTickCount() }.wrapping_sub(info.dwTime) as u64 / 1000)
}

#[cfg(not(windows))]
pub fn idle_seconds() -> Option<u64> {
    None
}

/// True while the Windows workstation is locked (the input desktop is not reachable then).
/// ponytail: polled; switch to WTS session notifications if the 5 s delay matters.
#[cfg(windows)]
pub fn session_locked() -> bool {
    use windows_sys::Win32::System::StationsAndDesktops::{
        CloseDesktop, OpenInputDesktop, DESKTOP_SWITCHDESKTOP,
    };
    // SAFETY: plain handle open/close, the handle is not used otherwise.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if desktop.is_null() {
            return true;
        }
        CloseDesktop(desktop);
    }
    false
}

#[cfg(not(windows))]
pub fn session_locked() -> bool {
    false
}
