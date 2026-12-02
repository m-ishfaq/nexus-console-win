// Cursor detection. Its local data is read by `tool_report`.

/** Whether Cursor is on this machine. On Windows the editor installs under
 *  %LOCALAPPDATA%\Programs\cursor and leaves `~\.cursor` empty or absent —
 *  checking that folder alone reported "not installed" for a real install. */
pub fn installed() -> bool {
    let has_dir = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .is_some_and(|home| {
            let home = home.to_string_lossy();
            [
                format!("{}/.cursor", home),
                format!("{}/.config/cursor", home),
            ]
            .iter()
            .any(|p| std::path::Path::new(p).is_dir())
        });
    let app_exe = std::env::var_os("LOCALAPPDATA").is_some_and(|local| {
        std::path::Path::new(&local)
            .join("Programs")
            .join("cursor")
            .join("Cursor.exe")
            .is_file()
    });
    has_dir
        || app_exe
        || crate::commands::on_path(&["cursor.exe", "cursor.cmd", "cursor-agent.exe"]).is_some()
}

#[tauri::command]
pub fn cursor_installed() -> bool {
    installed()
}
