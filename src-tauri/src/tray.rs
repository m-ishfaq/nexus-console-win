use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

/// One row in the tray's Active Services section. `running` drives the checkmark.
#[derive(Clone, serde::Deserialize)]
pub struct TrayService {
    name: String,
    running: bool,
}

/// The last service list the frontend pushed. Kept here so the menu can be
/// rebuilt for an unrelated reason (a profile stopped from the tray) without the
/// frontend having to re-send it.
#[derive(Default)]
pub struct TrayState(std::sync::Mutex<Vec<TrayService>>);

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Is the Homebrew module on? Read from the frontend's settings file, because
/// "no services to show" and "this user doesn't manage services here" must look
/// different in the menu — an empty list alone can't tell them apart.
fn homebrew_on(app: &AppHandle) -> bool {
    crate::settings::module_enabled(crate::settings::read(app).as_ref(), "homebrew")
}

fn profiles_on(app: &AppHandle) -> bool {
    crate::settings::module_enabled(crate::settings::read(app).as_ref(), "profiles")
}

/// Header + one (disabled, read-only) check row per service + Open Dashboard / Quit.
/// Check items are disabled on purpose: the tick is a status indicator, not a toggle.
/// With `show_services` false the whole section is gone — no header, no "No active
/// services" line for a feature the user switched off.
fn build_menu(
    app: &AppHandle,
    services: &[TrayService],
    show_services: bool,
    profiles: &[(String, String)],
    show_profiles: bool,
) -> tauri::Result<Menu<Wry>> {
    let header = MenuItem::with_id(app, "hdr", "Active Services", false, None::<&str>)?;
    let empty = MenuItem::with_id(app, "empty", "No active services", false, None::<&str>)?;
    let prof_header = MenuItem::with_id(app, "prof_hdr", "Running profiles", false, None::<&str>)?;
    let prof_empty = MenuItem::with_id(
        app,
        "prof_empty",
        "No running profiles",
        false,
        None::<&str>,
    )?;
    let sep_profiles = PredefinedMenuItem::separator(app)?;
    let sep_top = PredefinedMenuItem::separator(app)?;
    let sep_bottom = PredefinedMenuItem::separator(app)?;
    let open = MenuItem::with_id(app, "open", "Open Dashboard", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Nexus Console", true, None::<&str>)?;

    let rows = services
        .iter()
        .map(|s| {
            CheckMenuItem::with_id(
                app,
                format!("svc:{}", s.name),
                &s.name,
                false,
                s.running,
                None::<&str>,
            )
        })
        .collect::<tauri::Result<Vec<CheckMenuItem<Wry>>>>()?;

    // One click stops the profile through the same Rust path the app uses, so
    // shared services and shared projects are protected exactly the same way.
    let profile_rows = profiles
        .iter()
        .map(|(id, name)| {
            MenuItem::with_id(
                app,
                format!("profile:{id}"),
                format!("Stop “{name}”"),
                true,
                None::<&str>,
            )
        })
        .collect::<tauri::Result<Vec<MenuItem<Wry>>>>()?;

    let mut items: Vec<&dyn IsMenuItem<Wry>> = Vec::new();
    if show_services {
        items.push(&header);
        if rows.is_empty() {
            items.push(&empty);
        } else {
            items.extend(rows.iter().map(|r| r as &dyn IsMenuItem<Wry>));
        }
        items.push(&sep_top);
    }
    if show_profiles {
        items.push(&prof_header);
        if profile_rows.is_empty() {
            items.push(&prof_empty);
        } else {
            items.extend(profile_rows.iter().map(|row| row as &dyn IsMenuItem<Wry>));
        }
        items.push(&sep_profiles);
    }
    items.push(&open);
    items.push(&sep_bottom);
    items.push(&quit);
    Menu::with_items(app, &items)
}

/// Rebuild the tray menu from the service list the frontend last pushed and the
/// profiles the supervisor currently reports. Called after any profile or
/// service change, including a stop from the tray itself.
pub fn refresh(app: &AppHandle) {
    let services = app
        .state::<TrayState>()
        .0
        .lock()
        .map(|services| services.clone())
        .unwrap_or_default();
    let profiles = crate::commands::profiles::running_profile_names(app);
    if let Some(tray) = app.tray_by_id("main") {
        if let Ok(menu) = build_menu(
            app,
            &services,
            homebrew_on(app),
            &profiles,
            profiles_on(app),
        ) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let profiles = crate::commands::profiles::running_profile_names(app);
    let menu = build_menu(app, &[], homebrew_on(app), &profiles, profiles_on(app))?;
    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            let id = event.id.as_ref();
            match id {
                "open" => show_main(app),
                "quit" => app.exit(0),
                _ => {
                    // Service rows are disabled status indicators; a profile row
                    // is an action.
                    if let Some(profile_id) = id.strip_prefix("profile:") {
                        let app = app.clone();
                        let profile_id = profile_id.to_string();
                        tauri::async_runtime::spawn(async move {
                            let _ = crate::commands::profiles::profiles_stop(
                                app.clone(),
                                profile_id,
                                false,
                                false,
                            )
                            .await;
                            refresh(&app);
                        });
                    }
                }
            }
        });
    // Monochrome template glyph — macOS auto-tints it white/black for the menu bar
    // (like every native menu-bar app), instead of the colorful app icon.
    if let Ok(icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png")) {
        builder = builder.icon(icon).icon_as_template(true);
    }
    builder.build(app)?;
    Ok(())
}

/// Rebuild the tray menu with the current service list (checkmark = running).
/// Frontend pushes this on every reconcile so the menu mirrors the dashboard.
#[tauri::command]
pub fn set_tray_services(services: Vec<TrayService>, app: AppHandle) {
    if let Ok(mut state) = app.state::<TrayState>().0.lock() {
        *state = services;
    }
    refresh(&app);
}

/// Push the running-count label into the menu-bar (e.g. "2/4"). Empty clears it.
#[tauri::command]
pub fn set_tray_title(title: String, app: AppHandle) {
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_title(if title.is_empty() { None } else { Some(title) });
    }
}
