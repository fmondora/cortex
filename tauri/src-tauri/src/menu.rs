//! T16a: the app menu. The same as Tauri's default menu on macOS (app, File, Edit, View, Window, Help),
//! except ⌘W. The predefined «Close Window» item closes the window natively, before the page could say
//! anything; here File › Close Window is a Cortex item with ⌘W: while the Notes pane is visible (the
//! UI says so with `set_notes_tabs`) it reads «Close Tab» and asks the UI to close the active tab
//! (`close-tab` event), otherwise it closes the window. Window › Close Window (no shortcut) always
//! closes the window.

use tauri::menu::{
    AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu, HELP_SUBMENU_ID, WINDOW_SUBMENU_ID,
};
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
    let about = AboutMetadata {
        name: Some(pkg.name.clone()),
        version: Some(pkg.version.to_string()),
        ..Default::default()
    };
    let close = MenuItem::with_id(
        app,
        CLOSE_ID,
        CLOSE_WINDOW_LABEL,
        true,
        Some(CLOSE_ACCELERATOR),
    )?;
    let close_window =
        MenuItem::with_id(app, CLOSE_WINDOW_ID, CLOSE_WINDOW_LABEL, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            #[cfg(target_os = "macos")]
            &Submenu::with_items(
                app,
                pkg.name.clone(),
                true,
                &[
                    &PredefinedMenuItem::about(app, None, Some(about.clone()))?,
                    &PredefinedMenuItem::separator(app)?,
                    &PredefinedMenuItem::services(app, None)?,
                    &PredefinedMenuItem::separator(app)?,
                    &PredefinedMenuItem::hide(app, None)?,
                    &PredefinedMenuItem::hide_others(app, None)?,
                    &PredefinedMenuItem::separator(app)?,
                    &PredefinedMenuItem::quit(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "File",
                true,
                &[
                    &close,
                    #[cfg(not(target_os = "macos"))]
                    &PredefinedMenuItem::quit(app, None)?,
                ],
            )?,
            &Submenu::with_items(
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
            )?,
            #[cfg(target_os = "macos")]
            &Submenu::with_items(
                app,
                "View",
                true,
                &[&PredefinedMenuItem::fullscreen(app, None)?],
            )?,
            &Submenu::with_id_and_items(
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
            )?,
            &Submenu::with_id_and_items(
                app,
                HELP_SUBMENU_ID,
                "Help",
                true,
                &[
                    #[cfg(not(target_os = "macos"))]
                    &PredefinedMenuItem::about(app, None, Some(about))?,
                ],
            )?,
        ],
    )?;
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
}
