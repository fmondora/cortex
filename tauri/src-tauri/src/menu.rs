//! T16a: the app menu. The same as Tauri's default menu on macOS (app, File, Edit, View, Window, Help),
//! except ⌘W. The predefined «Close Window» item closes the window natively, before the page could say
//! anything; here File › Close Window is a Cortex item with ⌘W: while the Notes pane is visible (the
//! UI says so with `set_notes_tabs`) it reads «Close Tab» and asks the UI to close the active tab
//! (`close-tab` event), otherwise it closes the window. Window › Close Window (no shortcut) always
//! closes the window.
//! T21c: «Settings…» with ⌘, in the app submenu (after About, like macOS apps; in File elsewhere): it
//! asks the UI to open Settings (`open-settings` event). The UI handles ⌘, itself too, for when the
//! menu does not see the key; opening twice does not stack.
//! T35 (I34): «About Cortex Tauri» is a Cortex item on both systems (app submenu on macOS, Help on
//! Windows) instead of the native panel: it asks the UI to open its About view (`open-about` event),
//! which shows the version, the commit, the build date and the update flow.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu, HELP_SUBMENU_ID, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Runtime};

/// File › Close Tab / Close Window, with [`CLOSE_ACCELERATOR`].
pub const CLOSE_ID: &str = "cortex-close";
/// Window › Close Window: always the window.
pub const CLOSE_WINDOW_ID: &str = "cortex-close-window";
pub const CLOSE_ACCELERATOR: &str = "CmdOrCtrl+W";
pub const CLOSE_WINDOW_LABEL: &str = "Close Window";
pub const CLOSE_TAB_LABEL: &str = "Close Tab";
/// The event the UI receives for ⌘W while the Notes pane is visible.
pub const CLOSE_TAB_EVENT: &str = "close-tab";
/// T21c: «Settings…» (⌘,).
pub const SETTINGS_ID: &str = "cortex-settings";
pub const SETTINGS_LABEL: &str = "Settings…";
pub const SETTINGS_ACCELERATOR: &str = "CmdOrCtrl+,";
/// The event the UI receives for «Settings…».
pub const OPEN_SETTINGS_EVENT: &str = "open-settings";
/// T35: «About <app>», the in-app About view.
pub const ABOUT_ID: &str = "cortex-about";
/// The event the UI receives for «About …».
pub const OPEN_ABOUT_EVENT: &str = "open-about";

/// T35: the About item's text, as macOS names it.
pub fn about_label(app_name: &str) -> String {
    format!("About {app_name}")
}

/// Is this menu item «About …»?
pub fn opens_about(id: &str) -> bool {
    id == ABOUT_ID
}

/// The items of the app submenu (macOS), in order: what [`build`] creates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppItem {
    About,
    Separator,
    Settings,
    Services,
    Hide,
    HideOthers,
    Quit,
}

/// The app submenu, like macOS apps: About, Settings… (⌘,), Services, Hide, Quit.
pub const APP_SUBMENU: [AppItem; 10] = [
    AppItem::About,
    AppItem::Separator,
    AppItem::Settings,
    AppItem::Separator,
    AppItem::Services,
    AppItem::Separator,
    AppItem::Hide,
    AppItem::HideOthers,
    AppItem::Separator,
    AppItem::Quit,
];

/// Is this menu item «Settings…»?
pub fn opens_settings(id: &str) -> bool {
    id == SETTINGS_ID
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    CloseTab,
    CloseWindow,
}

/// What a menu item does: `None` for the items that are not ours.
pub fn close_action(id: &str, notes_tabs: bool) -> Option<CloseAction> {
    match id {
        CLOSE_ID if notes_tabs => Some(CloseAction::CloseTab),
        CLOSE_ID | CLOSE_WINDOW_ID => Some(CloseAction::CloseWindow),
        _ => None,
    }
}

/// The text of File › Close …
pub fn close_label(notes_tabs: bool) -> &'static str {
    if notes_tabs {
        CLOSE_TAB_LABEL
    } else {
        CLOSE_WINDOW_LABEL
    }
}

/// The menu, and the ⌘W item (its text follows the Notes pane).
pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<(Menu<R>, MenuItem<R>)> {
    let pkg = app.package_info();
    // T35: the in-app About on both systems, not the native panel.
    let about = MenuItem::with_id(app, ABOUT_ID, about_label(&pkg.name), true, None::<&str>)?;
    let close = MenuItem::with_id(
        app,
        CLOSE_ID,
        CLOSE_WINDOW_LABEL,
        true,
        Some(CLOSE_ACCELERATOR),
    )?;
    let close_window =
        MenuItem::with_id(app, CLOSE_WINDOW_ID, CLOSE_WINDOW_LABEL, true, None::<&str>)?;
    let settings = MenuItem::with_id(
        app,
        SETTINGS_ID,
        SETTINGS_LABEL,
        true,
        Some(SETTINGS_ACCELERATOR),
    )?;
    // macOS: the app submenu and View; elsewhere (Windows) Settings… and Quit in File, About in
    // Help, a window menu bar (`platform::ui::APP_SUBMENU`). Accelerators are `CmdOrCtrl+…`.
    let mac = crate::platform::ui::APP_SUBMENU;
    let app_items = if mac {
        APP_SUBMENU
            .iter()
            .map(|i| -> tauri::Result<Box<dyn tauri::menu::IsMenuItem<R>>> {
                Ok(match i {
                    AppItem::About => Box::new(about.clone()),
                    AppItem::Separator => Box::new(PredefinedMenuItem::separator(app)?),
                    AppItem::Settings => Box::new(settings.clone()),
                    AppItem::Services => Box::new(PredefinedMenuItem::services(app, None)?),
                    AppItem::Hide => Box::new(PredefinedMenuItem::hide(app, None)?),
                    AppItem::HideOthers => Box::new(PredefinedMenuItem::hide_others(app, None)?),
                    AppItem::Quit => Box::new(PredefinedMenuItem::quit(app, None)?),
                })
            })
            .collect::<tauri::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let app_refs: Vec<&dyn tauri::menu::IsMenuItem<R>> =
        app_items.iter().map(|b| b.as_ref()).collect();
    let app_submenu = if mac {
        Some(Submenu::with_items(app, pkg.name.clone(), true, &app_refs)?)
    } else {
        None
    };
    let file_quit = if mac {
        None
    } else {
        Some(PredefinedMenuItem::quit(app, None)?)
    };
    let mut file_items: Vec<&dyn tauri::menu::IsMenuItem<R>> = vec![&close];
    if let Some(quit) = &file_quit {
        file_items.push(&settings);
        file_items.push(quit);
    }
    let file = Submenu::with_items(app, "File", true, &file_items)?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let view = if mac {
        Some(Submenu::with_items(
            app,
            "View",
            true,
            &[&PredefinedMenuItem::fullscreen(app, None)?],
        )?)
    } else {
        None
    };
    let window = Submenu::with_id_and_items(
        app,
        WINDOW_SUBMENU_ID,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &close_window,
        ],
    )?;
    let help_about = if mac { None } else { Some(about.clone()) };
    let help_items: Vec<&dyn tauri::menu::IsMenuItem<R>> = help_about
        .iter()
        .map(|a| a as &dyn tauri::menu::IsMenuItem<R>)
        .collect();
    let help = Submenu::with_id_and_items(app, HELP_SUBMENU_ID, "Help", true, &help_items)?;
    let mut top: Vec<&dyn tauri::menu::IsMenuItem<R>> = Vec::new();
    if let Some(s) = &app_submenu {
        top.push(s);
    }
    top.push(&file);
    top.push(&edit);
    if let Some(v) = &view {
        top.push(v);
    }
    top.push(&window);
    top.push(&help);
    let menu = Menu::with_items(app, &top)?;
    Ok((menu, close))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmd_w_closes_a_tab_only_while_the_notes_pane_is_visible() {
        assert_eq!(close_action(CLOSE_ID, true), Some(CloseAction::CloseTab));
        assert_eq!(
            close_action(CLOSE_ID, false),
            Some(CloseAction::CloseWindow)
        );
        // Window › Close Window is always the window.
        assert_eq!(
            close_action(CLOSE_WINDOW_ID, true),
            Some(CloseAction::CloseWindow)
        );
        assert_eq!(close_action("something-else", true), None);
        assert_eq!(close_label(true), "Close Tab");
        assert_eq!(close_label(false), "Close Window");
        assert_eq!(CLOSE_ACCELERATOR, "CmdOrCtrl+W");
    }

    #[test]
    fn the_app_submenu_has_settings_with_cmd_comma_after_about() {
        // The layout `build` creates: About, then Settings… (⌘,), like macOS apps.
        assert_eq!(APP_SUBMENU[0], AppItem::About);
        assert_eq!(APP_SUBMENU[1], AppItem::Separator);
        assert_eq!(APP_SUBMENU[2], AppItem::Settings);
        assert_eq!(
            APP_SUBMENU
                .iter()
                .filter(|i| **i == AppItem::Settings)
                .count(),
            1
        );
        assert_eq!(APP_SUBMENU.last(), Some(&AppItem::Quit));
        assert_eq!(SETTINGS_LABEL, "Settings…");
        assert_eq!(SETTINGS_ACCELERATOR, "CmdOrCtrl+,");
        assert!(opens_settings(SETTINGS_ID));
        assert!(!opens_settings(CLOSE_ID));
        // Settings is not a close item.
        assert_eq!(close_action(SETTINGS_ID, true), None);
        assert_eq!(OPEN_SETTINGS_EVENT, "open-settings");
    }

    /// T35: About is a Cortex item (the in-app view), first in the app submenu on macOS.
    #[test]
    fn about_opens_the_in_app_view() {
        assert!(opens_about(ABOUT_ID));
        assert!(!opens_about(SETTINGS_ID));
        assert!(!opens_settings(ABOUT_ID));
        assert_eq!(close_action(ABOUT_ID, true), None);
        assert_eq!(about_label("Cortex Tauri"), "About Cortex Tauri");
        assert_eq!(OPEN_ABOUT_EVENT, "open-about");
        assert_eq!(APP_SUBMENU[0], AppItem::About);
    }
}
