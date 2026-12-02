// Freebuff detection. Its local data is read by `tool_report`.

/** Whether Freebuff is on this machine. The npm install lives entirely on
 *  PATH and writes no dotfolder, so folder-only detection hid a real install. */
pub fn installed() -> bool {
    let has_dir = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .is_some_and(|home| {
            let home = home.to_string_lossy();
            [
                format!("{}/.freebuff", home),
                format!("{}/.config/freebuff", home),
            ]
            .iter()
            .any(|p| std::path::Path::new(p).is_dir())
        });
    has_dir || crate::commands::on_path(&["freebuff.exe", "freebuff.cmd"]).is_some()
}

#[tauri::command]
pub fn freebuff_installed() -> bool {
    installed()
}
