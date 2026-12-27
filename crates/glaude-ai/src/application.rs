//! The GApplication: one window, keyboard shortcuts.

use adw::prelude::*;

use crate::window::{Context, MainWindow};
use crate::{APP_ID, APP_NAME};

const SHORTCUTS: &[(&str, &[&str])] = &[
    ("win.new-chat", &["<Control>n"]),
    ("win.reload", &["<Control>r", "F5"]),
    ("win.back", &["<Alt>Left"]),
    ("win.zoom-in", &["<Control>plus", "<Control>equal", "<Control>KP_Add"]),
    ("win.zoom-out", &["<Control>minus", "<Control>KP_Subtract"]),
    ("win.zoom-reset", &["<Control>0", "<Control>KP_0"]),
    ("window.close", &["<Control>w", "<Control>q"]),
];

/// Builds the application. `context` supplies the window's environment (tests pass their own).
pub fn build(context: Box<dyn Fn() -> Context>) -> adw::Application {
    gtk::glib::set_application_name(APP_NAME);
    let app = adw::Application::builder().application_id(APP_ID).build();
    for (action, keys) in SHORTCUTS {
        app.set_accels_for_action(action, keys);
    }
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        let main = MainWindow::new(context());
        main.window.set_application(Some(app));
        main.window.present();
    });
    app
}
