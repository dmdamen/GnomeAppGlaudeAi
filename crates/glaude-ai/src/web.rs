//! WebKit: the session on disk, and the rules every web view of the app follows.

use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use glaude_ai_core::downloads::destination;
use glaude_ai_core::site::{Place, Request, Site};
use glaude_ai_core::theme::{self, Style};
use gtk::{gio, glib};
use webkit::prelude::*;
use webkit::{NavigationAction, NavigationPolicyDecision, NavigationType, NetworkSession, PolicyDecisionType, WebView};

/// What the web views need from the app around them.
pub struct Host {
    pub site: Site,
    /// Opens an address in the user's own browser.
    pub open_outside: Box<dyn Fn(&str)>,
    pub toast: Box<dyn Fn(adw::Toast)>,
    pub present: Box<dyn Fn()>,
}

/// The sign-in and other site data, kept in `data` where only this user can read it.
pub fn session(data: &Path, cache: &Path) -> NetworkSession {
    let folder = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(data);
    if let Err(e) = folder {
        glib::g_warning!("glaude-ai", "could not create {}: {e}", data.display());
    }
    let session = NetworkSession::new(data.to_str(), cache.to_str());
    if let Some(cookies) = session.cookie_manager() {
        cookies.set_persistent_storage(
            &data.join("cookies.sqlite").to_string_lossy(),
            webkit::CookiePersistentStorage::Sqlite,
        );
        // Artifacts run in a frame from another domain and refuse to open without cookies,
        // which WebKitGTK denies such frames by default.
        cookies.set_accept_policy(webkit::CookieAcceptPolicy::Always);
    }
    session
}

/// Saves downloads in `folder` and says so.
pub fn save_downloads(session: &NetworkSession, folder: PathBuf, host: &Rc<Host>) {
    let host = host.clone();
    session.connect_download_started(move |_, download| {
        let folder = folder.clone();
        download.connect_decide_destination(move |download, name| {
            download.set_destination(&destination(&folder, name).to_string_lossy());
            true
        });
        // WebKit reports "finished" after a failure too.
        let failed = Rc::new(std::cell::Cell::new(false));
        download.connect_failed({
            let (host, failed) = (host.clone(), failed.clone());
            move |_, _| {
                failed.set(true);
                (host.toast)(adw::Toast::new("Download failed"));
            }
        });
        download.connect_finished({
            let host = host.clone();
            move |download| {
                if let (false, Some(path)) = (failed.get(), download.destination()) {
                    (host.toast)(downloaded(Path::new(path.as_str())));
                }
            }
        });
    });
}

fn downloaded(path: &Path) -> adw::Toast {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let toast = adw::Toast::builder().title(format!("Saved “{name}”")).use_markup(false).build();
    toast.set_button_label(Some("Show in Files"));
    let file = gio::File::for_path(path);
    toast.connect_button_clicked(move |_| {
        gtk::FileLauncher::new(Some(&file)).open_containing_folder(gtk::Window::NONE, gio::Cancellable::NONE, |_| {});
    });
    toast
}

/// The desktop's fonts and accent colour.
pub fn desktop_style() -> Style {
    let manager = adw::StyleManager::default();
    let family =
        |name: &str| gtk::pango::FontDescription::from_string(name).family().map(|f| f.to_string()).unwrap_or_default();
    let accent = manager.accent_color().to_rgba();
    Style {
        font: gtk::Settings::default().and_then(|s| s.gtk_font_name()).map(|n| family(&n)).unwrap_or_default(),
        mono_font: family(&manager.monospace_font_name()),
        accent: theme::hex(accent.red(), accent.green(), accent.blue()),
    }
}

pub fn apply_style(content: &webkit::UserContentManager, style: &Style) {
    content.remove_all_style_sheets();
    content.add_style_sheet(&webkit::UserStyleSheet::new(
        &theme::css(style),
        webkit::UserContentInjectedFrames::TopFrame,
        webkit::UserStyleLevel::User,
        &[],
        &[],
    ));
}

/// Applies the app's rules for links, new windows and permissions to `view`.
pub fn follow_rules(view: &WebView, host: &Rc<Host>) {
    view.connect_decide_policy({
        let host = host.clone();
        move |_, decision, kind| {
            let Some(decision) = decision.downcast_ref::<NavigationPolicyDecision>() else { return false };
            let Some(action) = decision.navigation_action() else { return false };
            let request = if kind == PolicyDecisionType::NewWindowAction {
                Request::Window
            } else if action.navigation_type() == NavigationType::LinkClicked {
                Request::Link
            } else {
                Request::Other
            };
            if stays(&action, request, &host) {
                return false;
            }
            decision.ignore();
            true
        }
    });
    // A script's `window.open` comes straight here, without a policy decision.
    view.connect_create({
        let host = host.clone();
        move |parent, action| stays(action, Request::Window, &host).then(|| popup(parent, &host).upcast())
    });
    view.connect_permission_request({
        let host = host.clone();
        move |view, request| permission(view, request, &host.site)
    });
    view.connect_show_notification({
        let host = host.clone();
        move |_, notification| {
            let host = host.clone();
            notification.connect_clicked(move |_| (host.present)());
            false
        }
    });
}

/// Whether the app shows the page `action` leads to. If not, a click opens it in the browser.
fn stays(action: &NavigationAction, request: Request, host: &Host) -> bool {
    let address = action.request().and_then(|r| r.uri()).unwrap_or_default();
    match host.site.place(&address, request) {
        Place::App => return true,
        // Only a click may start another program.
        Place::Outside if action.is_user_gesture() => (host.open_outside)(&address),
        Place::Outside | Place::Nowhere => {}
    }
    false
}

/// A window the site asked for, such as "Sign in with Google".
fn popup(parent: &WebView, host: &Rc<Host>) -> WebView {
    let view = WebView::builder().related_view(parent).vexpand(true).build();
    follow_rules(&view, host);
    let title = adw::WindowTitle::new(crate::APP_NAME, "");
    let bar = adw::HeaderBar::builder().title_widget(&title).build();
    let content = adw::ToolbarView::builder().content(&view).build();
    content.add_top_bar(&bar);
    let window =
        adw::Window::builder().title(crate::APP_NAME).default_width(560).default_height(720).content(&content).build();
    window.set_transient_for(parent.root().and_downcast_ref::<gtk::Window>());
    view.connect_uri_notify({
        let host = host.clone();
        move |view| {
            let address = view.uri().unwrap_or_default();
            title.set_subtitle(&host.site.foreign_host(&address).unwrap_or_default());
        }
    });
    view.connect_ready_to_show({
        let window = window.clone();
        move |_| window.present()
    });
    view.connect_close(move |_| window.close());
    view
}

/// Asks before the site may listen or watch. Everything else a page may ask for is refused,
/// except notifications and the names of microphones, for the site itself.
fn permission(view: &WebView, request: &webkit::PermissionRequest, site: &Site) -> bool {
    let ours = site.owns(&view.uri().unwrap_or_default());
    if ours && request.is::<webkit::UserMediaPermissionRequest>() {
        let request = request.clone();
        let dialog = microphone_dialog();
        dialog
            .connect_response(None, move |_, answer| if answer == "allow" { request.allow() } else { request.deny() });
        dialog.present(Some(view));
    } else if ours
        && (request.is::<webkit::NotificationPermissionRequest>()
            || request.is::<webkit::DeviceInfoPermissionRequest>())
    {
        request.allow();
    } else {
        request.deny();
    }
    true
}

pub fn microphone_dialog() -> adw::AlertDialog {
    let dialog = adw::AlertDialog::new(
        Some("Allow Microphone or Camera?"),
        Some("The page wants to use your microphone or camera, for example for voice input."),
    );
    dialog.add_responses(&[("deny", "_Deny"), ("allow", "_Allow")]);
    dialog.set_response_appearance("allow", adw::ResponseAppearance::Suggested);
    dialog.set_close_response("deny");
    dialog
}
