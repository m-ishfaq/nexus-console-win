// Qoder detection. Its local data is read by `tool_report`.

/** Whether Qoder is on this machine — two kinds of evidence: its config
 *  folders, or its CLI on PATH (the npm install writes no folder).
 *  The Qoder module hides entirely when neither exists. */
pub fn installed() -> bool {
    let has_dir = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .is_some_and(|home| {
            let home = home.to_string_lossy();
            [
                format!("{}/.qoder", home),
                format!("{}/.config/qoder", home),
            ]
            .iter()
            .any(|p| std::path::Path::new(p).is_dir())
        });
    has_dir || crate::commands::on_path(&["qoder.exe", "qoder.cmd"]).is_some()
}

#[tauri::command]
pub fn qoder_installed() -> bool {
    installed()
}
