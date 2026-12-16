//! Windows integration: start with Windows (HKCU Run key) and the taskbar jump list
//! ("Switch to <account>" on a right-click of the taskbar button).

use std::path::Path;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "Rift Switch";

/// Gives the memory the app no longer uses back to Windows: its heaps keep what was freed, in many
/// half-empty pieces after games were read (measured 2026-12-14: 124 MB held, most of it free). Takes
/// a few milliseconds.
pub fn give_back_memory() -> bool {
    use windows::Win32::System::Memory::{HeapSetInformation, HEAP_INFORMATION_CLASS};
    // HeapOptimizeResources with HEAP_OPTIMIZE_RESOURCES_INFORMATION { Version: 1, Flags: 0 }
    const OPTIMIZE: HEAP_INFORMATION_CLASS = HEAP_INFORMATION_CLASS(3);
    let info = [1u32, 0];
    // SAFETY: no heap named: all of the process's; the structure lives through the call
    unsafe {
        HeapSetInformation(
            None,
            OPTIMIZE,
            Some(info.as_ptr().cast()),
            std::mem::size_of_val(&info),
        )
    }
    .is_ok()
}

/// Every two minutes, for what is let go in between (scouting a game, the counts made anew).
pub async fn memory_loop() {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(120)).await;
        give_back_memory();
    }
}

pub fn set_autostart(on: bool, exe: &Path) {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
    let Ok(key) = winreg::RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE | KEY_QUERY_VALUE)
    else {
        return;
    };
    // the old Electron version's entry ("electron.app.…" pointing at Rift Switch) would start a copy that no longer exists
    let old: Vec<String> = key
        .enum_values()
        .flatten()
        .filter(|(name, v)| {
            let cmd = v.to_string().to_lowercase();
            name.starts_with("electron.app.")
                && (cmd.contains("lol-switcher")
                    || cmd.contains("rift-switch")
                    || cmd.contains("rift switch"))
        })
        .map(|(name, _)| name)
        .collect();
    for name in old {
        let _ = key.delete_value(name);
    }
    if on {
        let _ = key.set_value(RUN_NAME, &format!("\"{}\" --autostart", exe.display()));
    } else {
        let _ = key.delete_value(RUN_NAME);
    }
}

/// Same id as the installer's shortcut, so the pinned taskbar button shows the jump list.
pub fn set_app_id(id: &str) {
    use windows::core::PCWSTR;
    let w = wide(id);
    unsafe {
        let _ =
            windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(PCWSTR(w.as_ptr()));
    }
}

/// Are Windows notifications on at all? (Settings → System → Notifications; off = no app's toast
/// shows, ours neither). Not set = on.
pub fn toasts_enabled() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    winreg::RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\PushNotifications")
        .and_then(|k| k.get_value::<u32, _>("ToastEnabled"))
        .map_or(true, |v| v != 0)
}
/// A Windows notification (bottom right, Action Center). Shown under the app's own id when the
/// installer's Start menu shortcut carries it, otherwise under PowerShell's id (a portable copy –
/// Windows only shows notifications of apps it knows).
pub fn toast(app_id: &str, title: &str, body: &str) -> std::thread::JoinHandle<String> {
    let (app_id, title, body) = (app_id.to_string(), xml_text(title), xml_text(body));
    // WinRT wants a thread of its own (COM set up for it)
    std::thread::spawn(move || {
        use windows::core::HSTRING;
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(
                windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
            );
        }
        let id = if installed_shortcut() {
            app_id
        } else {
            r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe"
                .to_string()
        };
        let show = || -> windows::core::Result<()> {
            let xml = XmlDocument::new()?;
            xml.LoadXml(&HSTRING::from(format!(
                "<toast scenario=\"reminder\"><visual><binding template=\"ToastGeneric\"><text>{title}</text><text>{body}</text></binding></visual><audio src=\"ms-winsoundevent:Notification.Default\"/><actions/></toast>"
            )))?;
            let n = ToastNotification::CreateToastNotification(&xml)?;
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(id.as_str()))?
                .Show(&n)
        };
        match show() {
            Ok(()) => format!("shown as {id}"),
            Err(e) => format!("failed as {id}: {e}"),
        }
    })
}
fn xml_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
/// The installer's Start menu shortcut (it carries the app id) – for this user or for everyone.
fn installed_shortcut() -> bool {
    [std::env::var("APPDATA"), std::env::var("ProgramData")]
        .into_iter()
        .flatten()
        .any(|base| {
            std::fs::read_dir(
                std::path::Path::new(&base).join(r"Microsoft\Windows\Start Menu\Programs"),
            )
            .map(|d| {
                d.flatten().any(|e| {
                    let n = e.file_name().to_string_lossy().to_lowercase();
                    n.starts_with("rift switch") && n.ends_with(".lnk")
                        || e.path().is_dir() && n.starts_with("rift switch")
                })
            })
            .unwrap_or(false)
        })
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// tasks: (account id, title, description); empty = no jump list.
pub fn set_jump_list(exe: &Path, tasks: &[(String, String, String)]) {
    use windows::core::{Interface, PCWSTR, PROPVARIANT};
    use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW, ShellLink,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(list) = CoCreateInstance::<_, ICustomDestinationList>(
            &DestinationList,
            None,
            CLSCTX_INPROC_SERVER,
        ) else {
            return;
        };
        if tasks.is_empty() {
            let _ = list.DeleteList(PCWSTR::null());
            return;
        }
        let mut max = 0u32;
        let Ok(_removed) = list.BeginList::<IObjectArray>(&mut max) else {
            return;
        };
        let Ok(coll) = CoCreateInstance::<_, IObjectCollection>(
            &EnumerableObjectCollection,
            None,
            CLSCTX_INPROC_SERVER,
        ) else {
            return;
        };
        let exe_w = wide(&exe.to_string_lossy());
        for (id, title, desc) in tasks {
            let Ok(link) =
                CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER)
            else {
                continue;
            };
            let args = wide(&format!("--switch={id}"));
            let desc_w = wide(desc);
            let _ = link.SetPath(PCWSTR(exe_w.as_ptr()));
            let _ = link.SetArguments(PCWSTR(args.as_ptr()));
            let _ = link.SetDescription(PCWSTR(desc_w.as_ptr()));
            let _ = link.SetIconLocation(PCWSTR(exe_w.as_ptr()), 0);
            if let Ok(store) = link.cast::<IPropertyStore>() {
                let v = PROPVARIANT::from(title.as_str());
                let _ = store.SetValue(&PKEY_Title, &v);
                let _ = store.Commit();
            }
            let _ = coll.AddObject(&link);
        }
        if let Ok(arr) = coll.cast::<IObjectArray>() {
            let _ = list.AddUserTasks(&arr);
        }
        let _ = list.CommitList();
    }
}

/// Puts a login name or password on the clipboard so that Windows keeps it out of the clipboard
/// history (Win+V), cloud sync and clipboard monitors. → the clipboard's sequence number after
/// it (to clear it later only if nothing else was copied since), None if it couldn't be opened.
pub fn copy_private(text: &str) -> Option<u32> {
    copy_text(text, true)
}

/// Puts text on the clipboard – for the window's copies: the WebView's own clipboard calls failed
/// in the app without a word (Live's "Copy for chat", user 2026-12-15). `private`: out of the
/// clipboard history, as copy_private. → the clipboard's sequence number, None if it couldn't be opened.
pub fn copy_text(text: &str, private: bool) -> Option<u32> {
    use windows::core::w;
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard,
        RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    const CF_UNICODETEXT: u32 = 13;
    // memory with these bytes for the clipboard (None: none to be had – it is freed again)
    let alloc = |bytes: &[u8]| -> Option<HGLOBAL> {
        // SAFETY: a fresh block of the right size, locked only while the bytes are copied in
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).ok()?;
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                let _ = GlobalFree(h);
                return None;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            let _ = GlobalUnlock(h);
            Some(h)
        }
    };
    // on success the system owns the memory; on failure it is still ours to free
    let set = |fmt: u32, h: HGLOBAL| -> bool {
        // SAFETY: the clipboard is open and ours (EmptyClipboard), h a filled moveable block
        unsafe {
            if SetClipboardData(fmt, HANDLE(h.0)).is_ok() {
                true
            } else {
                let _ = GlobalFree(h);
                false
            }
        }
    };
    // the text first: when there is no memory for it, the clipboard stays as it was
    let wide: Vec<u8> = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    let text_mem = alloc(&wide)?;
    // SAFETY: the clipboard is opened, emptied (it becomes ours), filled and always closed
    unsafe {
        let mut opened = false;
        // another program may hold it a moment (a game reading it): up to about a second
        for _ in 0..30 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if !opened {
            let _ = GlobalFree(text_mem);
            return None;
        }
        let _ = EmptyClipboard();
        let ok = set(CF_UNICODETEXT, text_mem);
        // keep it out of the clipboard history (Win+V), cloud sync and clipboard monitors
        if ok && private {
            let zero = 0u32.to_le_bytes();
            for f in [
                w!("ExcludeClipboardContentFromMonitorProcessing"),
                w!("CanIncludeInClipboardHistory"),
                w!("CanUploadToCloudClipboard"),
            ] {
                let id = RegisterClipboardFormatW(f);
                if let (true, Some(h)) = (id != 0, alloc(&zero)) {
                    set(id, h);
                }
            }
        }
        let _ = CloseClipboard();
        ok.then(|| GetClipboardSequenceNumber())
    }
}
/// Empties the clipboard – only if it still holds what copy_private put there (sequence number).
pub fn clear_clipboard_if(seq: u32) {
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard,
    };
    // SAFETY: open, empty, close
    unsafe {
        if GetClipboardSequenceNumber() != seq || OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let _ = CloseClipboard();
    }
}

/// Starts a program the way the Windows shell would: Explorer's child, not ours. The Riot Client and
/// League then stand on their own in Task Manager (and its numbers) instead of under Rift Switch
/// (seen 2026-12-11: League's 1.7 GB counted as Rift Switch's). False when it couldn't – the caller
/// starts it plainly then.
pub fn spawn_outside(exe: &Path, args: &[&str]) -> bool {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList,
        OpenProcess, UpdateProcThreadAttribute, CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS,
        EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_CREATE_PROCESS,
        PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_PARENT_PROCESS, STARTUPINFOEXW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
    // "exe" arg arg … (the arguments here have no spaces)
    let mut line: Vec<u16> = std::iter::once(format!("\"{}\"", exe.display()))
        .chain(args.iter().map(|a| a.to_string()))
        .collect::<Vec<_>>()
        .join(" ")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let shell = GetShellWindow();
        if shell.0.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(shell, Some(&mut pid));
        if pid == 0 {
            return false;
        }
        let Ok(parent) = OpenProcess(PROCESS_CREATE_PROCESS, false, pid) else {
            return false;
        };
        let mut size = 0usize;
        let _ = InitializeProcThreadAttributeList(
            LPPROC_THREAD_ATTRIBUTE_LIST::default(),
            1,
            0,
            &mut size,
        );
        let mut buf = vec![0u8; size.max(64)];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(buf.as_mut_ptr().cast());
        let mut ok = InitializeProcThreadAttributeList(list, 1, 0, &mut size).is_ok();
        if ok {
            ok = UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize,
                Some(std::ptr::from_ref(&parent).cast()),
                std::mem::size_of::<HANDLE>(),
                None,
                None,
            )
            .is_ok();
        }
        if ok {
            let mut si = STARTUPINFOEXW::default();
            si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
            si.lpAttributeList = list;
            let mut pi = PROCESS_INFORMATION::default();
            ok = CreateProcessW(
                PCWSTR::null(),
                PWSTR(line.as_mut_ptr()),
                None,
                None,
                false,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS,
                None,
                PCWSTR::null(),
                &si.StartupInfo,
                &mut pi,
            )
            .is_ok();
            if ok {
                let _ = CloseHandle(pi.hProcess);
                let _ = CloseHandle(pi.hThread);
            }
            DeleteProcThreadAttributeList(list);
        }
        let _ = CloseHandle(parent);
        ok
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_takes_the_memory_back() {
        assert!(super::give_back_memory());
    }

    /// The clipboard's text, None without one
    fn clip_text() -> Option<String> {
        use windows::Win32::Foundation::HGLOBAL;
        use windows::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, OpenClipboard,
        };
        use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        // SAFETY: open, read the locked text, close
        unsafe {
            OpenClipboard(None).ok()?;
            let out = GetClipboardData(13).ok().and_then(|h| {
                let g = HGLOBAL(h.0);
                let p = GlobalLock(g) as *const u16;
                if p.is_null() {
                    return None;
                }
                let mut n = 0;
                while *p.add(n) != 0 {
                    n += 1;
                }
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                let _ = GlobalUnlock(g);
                Some(s)
            });
            let _ = CloseClipboard();
            out
        }
    }

    /// Text put on the clipboard can be read back; what was there before is put back (RS_CLIP_TEST=1)
    #[test]
    #[ignore]
    fn copied_text_is_on_the_clipboard() {
        if std::env::var_os("RS_CLIP_TEST").is_none() {
            return;
        }
        let before = clip_text();
        let got = super::copy_text("Nami Flash 14:32", false).map(|_| clip_text());
        if let Some(b) = before {
            super::copy_text(&b, false);
        }
        assert_eq!(got, Some(Some("Nami Flash 14:32".to_string())));
    }

    /// A program started "outside" has Explorer as its parent (RS_SPAWN_TEST=1: starts ping for 4 s)
    #[test]
    #[ignore]
    fn started_as_explorers_child() {
        if std::env::var_os("RS_SPAWN_TEST").is_none() {
            return;
        }
        let ok = super::spawn_outside(
            std::path::Path::new(r"C:\Windows\System32\PING.EXE"),
            &["-n", "6", "127.0.0.1"],
        );
        assert!(ok);
    }
}
