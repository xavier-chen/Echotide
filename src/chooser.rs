#[cfg(not(target_os = "linux"))]
use anyhow::Result;
#[cfg(not(target_os = "linux"))]
use std::path::PathBuf;

#[cfg(target_os = "linux")]
pub use crate::portal::choose_plugin;

#[cfg(windows)]
pub fn choose_plugin() -> Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let filter: Vec<u16> = "Echotide (*.rhai)\0*.rhai\0\0".encode_utf16().collect();
    let mut file = vec![0u16; 32768];
    let mut opts = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrFilter: filter.as_ptr(),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    // Both UTF-16 buffers live through the synchronous system dialog.
    anyhow::ensure!(unsafe { GetOpenFileNameW(&mut opts) } != 0, "未选择文件");
    let end = file.iter().position(|&ch| ch == 0).unwrap_or(file.len());
    Ok(std::ffi::OsString::from_wide(&file[..end]).into())
}
#[cfg(target_os = "macos")]
pub fn choose_plugin() -> Result<PathBuf> {
    let output = std::process::Command::new("/usr/bin/osascript")
        .args([
            "-e",
            r#"POSIX path of (choose file with prompt "选择 .rhai 听澜插件")"#,
        ])
        .output()?;
    anyhow::ensure!(output.status.success(), "未选择文件");
    Ok(String::from_utf8(output.stdout)?
        .trim_end_matches('\n')
        .into())
}
