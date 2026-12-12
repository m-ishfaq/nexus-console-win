// Nexus Console — Tauri core.

mod app_lock;
mod brew;
mod commands;
mod context;
mod doctor;
mod error;
mod platform;
mod project;
mod pty;
mod quit;
mod session;
mod settings;
mod tray;
mod util;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // single-instance MUST be registered first (focuses the existing window
        // instead of launching a second copy).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_store::Builder::new().build())
        // Exclude VISIBLE: the plugin's on-window-ready restore would show() the
        // window before the webview paints, defeating `visible: false` (the
        // frontend shows the window itself once the splash is ready). Geometry
        // still restores — while hidden, so no resize jump either.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::all()
                        & !tauri_plugin_window_state::StateFlags::VISIBLE,
                )
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let ctx = context::discover();
            let brew_bin = ctx.brew_bin.clone();
            app.manage(ctx);
            app.manage(context::BrewVersion::default());
            app.manage(brew::BrewLock::default());
            app.manage(commands::services::ServicesCache::default());
            #[cfg(windows)]
            app.manage(platform::windows::supervisor::ProjectSupervisor::default());
            app.manage(commands::profiles::ProfileServiceLedger::default());
            app.manage(commands::profiles::ProfileWindowLedger::default());
            app.manage(tray::TrayState::default());
            app.manage(pty::PtyManager::default());
            app.manage(session::SessionServices::default());
            app.manage(app_lock::AppLock::new(app.path().app_data_dir()?));
            tray::build_tray(app.handle())?;
            // Windows draws its own titlebar in the React shell (brand + window
            // controls); keeping the native frame would show a second, duplicate
            // header. macOS keeps the native overlay titlebar/traffic lights.
            #[cfg(windows)]
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_decorations(false);
                platform::windows::webview::disable_browser_accelerators(&window);
            }
            // Profiles the user marked `autoStart`. Delayed so the window paints
            // first; started once per launch, never confirmed, never on a reload.
            {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let _ = tauri::async_runtime::spawn_blocking(|| {
                        std::thread::sleep(std::time::Duration::from_secs(2));
                    })
                    .await;
                    commands::profiles::start_auto_profiles(handle).await;
                });
            }
            // Doctor tray automation (opt-in via Archiver settings): daily
            // auto-archive + VACUUM-when-VSCode-closes. Daemon thread, 5-min tick.
            // macOS-only for now: its VSCode half shells out to ps/kill/lsof, which
            // have no Windows implementation yet (Phase 5).
            #[cfg(not(windows))]
            doctor::scheduler::start(app.handle().clone());
            // brew --version costs 100-500ms — resolve it off the startup path so
            // it never blocks first paint. Consumers render "v—" until it lands.
            if let Some(bin) = brew_bin {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Some(v) = context::resolve_brew_version(&bin) {
                        *handle.state::<context::BrewVersion>().0.write().unwrap() = Some(v);
                    }
                });
            }
            Ok(())
        })
        // X closes to the tray — services keep running. Real quit is Cmd+Q / tray Quit.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::confirm_bulk,
            commands::trust_tap,
            commands::app::quit_app,
            commands::app_lock::app_lock_status,
            commands::app_lock::app_lock_enable,
            commands::app_lock::app_lock_enable_hello,
            commands::app_lock::app_lock_switch_to_hello,
            commands::app_lock::app_lock_switch_to_password,
            commands::app_lock::app_lock_change,
            commands::app_lock::app_lock_disable,
            commands::app_lock::app_lock_hello_availability,
            commands::app_lock::app_lock_set_grace,
            commands::app_lock::app_lock_unlock,
            commands::app_lock::app_lock_unlock_hello,
            commands::app_lock::app_lock_lock,
            commands::context::get_app_context,
            commands::system::get_system_metrics,
            commands::doctor::doctor_scan,
            commands::doctor::doctor_deep_scan,
            commands::doctor::doctor_cancel_deep_scan,
            commands::doctor::doctor_fix,
            commands::doctor::doctor_journal,
            commands::doctor::doctor_export,
            commands::archiver::claude_installed,
            commands::archiver::claude_projects,
            commands::archiver::claude_sessions,
            commands::archiver::claude_chat,
            commands::archiver::claude_archive,
            commands::archiver::claude_archive_files,
            commands::archiver::claude_archived,
            commands::archiver::claude_restore,
            commands::archiver::claude_delete,
            commands::archiver::claude_delete_live,
            commands::archiver::claude_settings,
            commands::archiver::claude_set_retention,
            commands::opencode::opencode_installed,
            commands::runtime::runtime_list,
            commands::chats::chat_index,
            commands::chats::chat_transcript,
            commands::database::database_list,
            commands::database::database_inspect,
            commands::database::database_sqlite_rows,
            commands::database::database_sqlite_exec,
            commands::database::database_sqlite_schema,
            commands::database::database_sqlite_overview,
            commands::database_servers::database_servers,
            commands::database_servers::database_server_tables,
            commands::database_servers::database_server_rows,
            commands::database_servers::database_server_exec,
            commands::database_servers::database_server_schema,
            commands::database_servers::database_server_overview,
            commands::database_transfer::database_export_sqlite,
            commands::database_transfer::database_export_server,
            commands::database_transfer::database_import_sqlite,
            commands::database_transfer::database_import_server,
            commands::docker::docker_status,
            commands::docker::docker_start_engine,
            commands::docker::docker_containers,
            commands::docker::docker_start_container,
            commands::docker::docker_stop_container,
            commands::opencode::opencode_version,
            commands::opencode::opencode_projects,
            commands::opencode::opencode_sessions,
            commands::opencode::opencode_messages,
            commands::system::open_external_url,
            commands::tool_report::tool_report,
            commands::activity::activity_list,
            commands::activity::activity_clear,
            commands::config::config_backup,
            commands::config::config_backups,
            commands::config::config_restore,
            commands::database_connections::database_connections,
            commands::database_connections::database_connection_save,
            commands::database_connections::database_connection_delete,
            commands::database_connections::database_connection_test,
            commands::database_connections::database_connection_databases,
            commands::database_connections::database_connection_tables,
            commands::database_connections::database_connection_rows,
            commands::credentials::credentials_list,
            commands::credentials::credential_save,
            commands::credentials::credential_delete,
            commands::credentials::credential_delete_many,
            commands::credentials::credential_reveal,
            commands::credentials::credential_generate,
            commands::credentials::credential_export,
            commands::credentials::credential_import,
            commands::profiles::profiles_list,
            commands::profiles::profiles_create,
            commands::profiles::profiles_update,
            commands::profiles::profiles_stop_preview,
            commands::projects::open_project_in_terminal,
            commands::projects::git_status,
            commands::project_logs::project_log_reveal,
            commands::project_logs::project_log_export,
            commands::profiles::profiles_delete,
            commands::profiles::profiles_start,
            commands::profiles::profiles_stop,
            commands::qoder::qoder_installed,
            commands::freebuff::freebuff_installed,
            commands::cursor::cursor_installed,
            commands::vscode::vscode_cleanup_orphans,
            commands::vscode::vscode_vacuum,
            commands::services::list_services,
            commands::services::start_service,
            commands::services::stop_service,
            commands::services::restart_service,
            commands::services::service_action_elevated,
            commands::services::redis_service_action,
            commands::services::set_link_intent,
            commands::services::install_formula,
            commands::services::search_formulae,
            commands::services::formula_versions,
            commands::services::uninstall_formula,
            commands::projects::detect_project,
            commands::projects::pick_project_folder,
            commands::projects::open_project_url,
            commands::projects::open_project_in_editor,
            commands::projects::launch_project,
            commands::projects::stop_project,
            commands::projects::list_project_runs,
            commands::projects::project_output,
            commands::ports::list_ports,
            commands::projects::check_port_conflicts,
            commands::ports::kill_process,
            commands::processes::list_processes,
            commands::processes::end_process,
            commands::packages::list_packages,
            commands::packages::packages_outdated,
            commands::packages::package_dependents,
            commands::packages::upgrade_package,
            commands::packages::upgrade_all,
            commands::packages::package_info,
            commands::packages::update_homebrew,
            commands::notepad::notepad_open,
            commands::notepad::notepad_save,
            commands::notepad::notepad_pick_file,
            commands::notepad::notepad_pick_files,
            commands::notepad::notepad_pick_save_path,
            commands::notepad::notepad_open_external,
            commands::wsl::wsl_status,
            commands::wsl::wsl_start_distro,
            commands::wsl::wsl_terminate_distro,
            commands::wsl::wsl_shutdown,
            commands::hosts::hosts_read,
            commands::hosts::hosts_save,
            commands::env::env_list,
            commands::env::env_set,
            commands::env::env_delete,
            commands::env::env_path_set,
            commands::startup::startup_list,
            commands::startup::startup_set_enabled,
            commands::temp::temp_scan,
            commands::temp::temp_clean,
            commands::files::files_drives,
            commands::files::files_list,
            commands::files::files_open,
            commands::files::files_reveal,
            commands::files::files_properties,
            commands::files::files_search,
            commands::files::files_preview,
            commands::files::files_places,
            commands::files::files_open_terminal,
            commands::files::files_new_folder,
            commands::files::files_rename,
            commands::files::files_delete,
            pty::pty_open,
            pty::pty_write,
            pty::pty_resize,
            pty::pty_kill,
            tray::set_tray_title,
            tray::set_tray_services
        ])
        .build(tauri::generate_context!())
        .expect("error while building Nexus Console")
        .run(|app, event| {
            // On real quit: kill PTYs + stop explicitly-unlinked running services.
            if let tauri::RunEvent::ExitRequested { .. } = event {
                // Nothing we started may outlive the window: PTYs and supervised
                // project trees are killed here (jobs also carry KILL_ON_JOB_CLOSE).
                #[cfg(windows)]
                app.state::<platform::windows::supervisor::ProjectSupervisor>()
                    .shutdown();
                app.state::<pty::PtyManager>().kill_all();
                quit::stop_session_services(app);
            }
        });
}
