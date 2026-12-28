//! The main window: a header bar, the site, and native pages for when it cannot load.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use glaude_ai_core::settings::{Settings, zoomed};
use glaude_ai_core::site::{HOME, Site, chat_title};
use gtk::{gio, glib};
use webkit::prelude::*;
use webkit::{LoadEvent, NetworkSession, WebView};

use crate::web::{self, Host};
use crate::{APP_ID, APP_NAME};

/// The window's environment. Tests use a local server and temporary folders.
pub struct Context {
    pub site: Site,
    pub data: PathBuf,
    pub cache: PathBuf,
    pub settings_file: PathBuf,
    pub downloads: PathBuf,
    pub open_outside: Box<dyn Fn(&str)>,
}

impl Context {
    pub fn system() -> Context {
        let name = "glaude-ai";
        Context {
            site: Site::new(HOME).expect("the home address is valid"),
            data: glib::user_data_dir().join(name),
            cache: glib::user_cache_dir().join(name),
            settings_file: glib::user_config_dir().join(name).join("settings"),
            downloads: glib::user_special_dir(glib::UserDirectory::Downloads).unwrap_or_else(glib::home_dir),
            open_outside: Box::new(|address| {
                gtk::UriLauncher::new(address).launch(gtk::Window::NONE, gio::Cancellable::NONE, |_| {});
            }),
        }
    }
}

pub struct MainWindow {
    pub window: adw::ApplicationWindow,
    pub view: WebView,
    pub title: adw::WindowTitle,
    pub stack: gtk::Stack,
    pub problem: adw::StatusPage,
    pub retry: gtk::Button,
    pub toasts: adw::ToastOverlay,
    session: NetworkSession,
    host: Rc<Host>,
    settings: Cell<Settings>,
    settings_file: PathBuf,
    /// The address to try again after a failure.
    failed: RefCell<Option<String>>,
}

impl MainWindow {
    pub fn new(ctx: Context) -> Rc<MainWindow> {
        let settings = Settings::load(&ctx.settings_file);
        let session = web::session(&ctx.data, &ctx.cache);

        // Notifications of the site need no question: it has its own setting for them.
        let web_context = webkit::WebContext::new();
        let origin = webkit::SecurityOrigin::for_uri(ctx.site.home());
        web_context.connect_initialize_notification_permissions(move |c| {
            c.initialize_notification_permissions(&[&origin], &[]);
        });
        let web_settings = webkit::Settings::new();
        web_settings.set_enable_media_stream(true);
        web_settings.set_enable_webrtc(true);
        web_settings.set_javascript_can_access_clipboard(true);
        let content = webkit::UserContentManager::new();
        web::apply_style(&content, &web::desktop_style());
        let view = WebView::builder()
            .web_context(&web_context)
            .network_session(&session)
            .settings(&web_settings)
            .user_content_manager(&content)
            .zoom_level(settings.zoom)
            .build();

        let title = adw::WindowTitle::new(APP_NAME, "");
        let header = adw::HeaderBar::builder().title_widget(&title).build();
        header.pack_start(&button("go-previous-symbolic", "Back", "win.back"));
        header.pack_start(&button("view-refresh-symbolic", "Reload", "win.reload"));
        header.pack_end(
            &gtk::MenuButton::builder()
                .icon_name("open-menu-symbolic")
                .tooltip_text("Main Menu")
                .primary(true)
                .menu_model(&menu())
                .build(),
        );
        header.pack_end(&button("document-edit-symbolic", "New Chat", "win.new-chat"));

        let retry = gtk::Button::builder().label("_Retry").use_underline(true).halign(gtk::Align::Center).build();
        retry.add_css_class("pill");
        retry.add_css_class("suggested-action");
        let problem = adw::StatusPage::builder().child(&retry).build();
        let stack = gtk::Stack::new();
        stack.add_named(&view, Some("site"));
        stack.add_named(&problem, Some("problem"));
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&stack));
        let toolbar = adw::ToolbarView::builder().content(&toasts).build();
        toolbar.add_top_bar(&header);
        let window = adw::ApplicationWindow::builder()
            .title(APP_NAME)
            .default_width(settings.width)
            .default_height(settings.height)
            .maximized(settings.maximized)
            .width_request(360)
            .height_request(300)
            .content(&toolbar)
            .build();

        let host = Rc::new(Host {
            site: ctx.site,
            open_outside: ctx.open_outside,
            toast: Box::new({
                let toasts = toasts.downgrade();
                move |toast| {
                    if let Some(toasts) = toasts.upgrade() {
                        toasts.add_toast(toast);
                    }
                }
            }),
            present: Box::new({
                let window = window.downgrade();
                move || {
                    if let Some(window) = window.upgrade() {
                        window.present();
                    }
                }
            }),
        });
        web::follow_rules(&view, &host);
        web::save_downloads(&session, ctx.downloads, &host);
        follow_desktop_style(&content);

        let this = Rc::new(MainWindow {
            window,
            view,
            title,
            stack,
            problem,
            retry,
            toasts,
            session,
            host,
            settings: Cell::new(settings),
            settings_file: ctx.settings_file,
            failed: RefCell::new(None),
        });
        this.add_actions();
        this.follow_page();
        // The window owns everything else, for as long as it is open.
        let keep = this.clone();
        this.window.connect_close_request(move |_| {
            keep.remember();
            glib::Propagation::Proceed
        });
        this.view.load_uri(this.host.site.home());
        this
    }

    fn add_actions(self: &Rc<Self>) {
        type Run = fn(&Rc<MainWindow>);
        let actions: [(&str, Run); 8] = [
            ("back", |w| w.view.go_back()),
            ("reload", |w| w.reload()),
            ("new-chat", |w| w.open(&w.host.site.new_chat())),
            ("zoom-in", |w| w.zoom(zoomed(w.view.zoom_level(), 1))),
            ("zoom-out", |w| w.zoom(zoomed(w.view.zoom_level(), -1))),
            ("zoom-reset", |w| w.zoom(1.0)),
            ("sign-out", |w| w.sign_out_dialog().present(Some(&w.window))),
            ("about", |w| about().present(Some(&w.window))),
        ];
        for (name, run) in actions {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| with(&weak, run));
            self.window.add_action(&action);
        }
        self.action("back").set_enabled(false);
        self.retry.connect_clicked({
            let weak = Rc::downgrade(self);
            move |_| with(&weak, |w| w.reload())
        });
    }

    fn action(&self, name: &str) -> gio::SimpleAction {
        self.window.lookup_action(name).and_downcast().expect("the window has this action")
    }

    /// Keeps the title, back button and problem page in step with the web view.
    fn follow_page(self: &Rc<Self>) {
        let update = {
            let weak = Rc::downgrade(self);
            move || with(&weak, |w| w.show_address())
        };
        self.view.connect_title_notify({
            let update = update.clone();
            move |_| update()
        });
        self.view.connect_uri_notify({
            let update = update.clone();
            move |_| update()
        });
        if let Some(history) = self.view.back_forward_list() {
            // The bindings have no typed version of this signal.
            history.connect_local("changed", false, move |_| {
                update();
                None
            });
        }
        self.view.connect_load_changed({
            let weak = Rc::downgrade(self);
            move |_, event| {
                if event == LoadEvent::Committed {
                    with(&weak, |w| w.show_site());
                }
            }
        });
        self.view.connect_load_failed({
            let weak = Rc::downgrade(self);
            move |_, _, address, error| {
                // Following another link, or a download, also ends a load.
                let interrupted = error.matches(webkit::NetworkError::Cancelled)
                    || error.matches(webkit::PolicyError::FrameLoadInterruptedByPolicyChange);
                if !interrupted {
                    let text = "Check your internet connection and try again.";
                    with(&weak, |w| w.show_problem("network-offline-symbolic", "Can’t Reach Claude", text, address));
                }
                true
            }
        });
        self.view.connect_web_process_terminated({
            let weak = Rc::downgrade(self);
            move |view, _| {
                let address = view.uri().unwrap_or_default();
                let text = "The page stopped working. Your chats are safe on the server.";
                with(&weak, |w| w.show_problem("dialog-error-symbolic", "The Page Crashed", text, &address));
            }
        });
    }

    fn show_address(&self) {
        let address = self.view.uri().unwrap_or_default();
        let title = self.view.title().unwrap_or_default();
        let title = chat_title(&title);
        self.title.set_title(if title.is_empty() { APP_NAME } else { title });
        self.title.set_subtitle(&self.host.site.foreign_host(&address).unwrap_or_default());
        self.action("back").set_enabled(self.view.can_go_back());
    }

    fn show_site(&self) {
        self.failed.take();
        self.stack.set_visible_child_name("site");
    }

    fn show_problem(&self, icon: &str, title: &str, text: &str, address: &str) {
        self.problem.set_icon_name(Some(icon));
        self.problem.set_title(title);
        self.problem.set_description(Some(text));
        self.failed.replace(Some(address.to_string()));
        self.stack.set_visible_child_name("problem");
    }

    fn open(&self, address: &str) {
        self.view.load_uri(address);
    }

    fn reload(&self) {
        let failed = self.failed.borrow().clone();
        match failed {
            Some(address) => self.open(&address),
            None => self.view.reload(),
        }
    }

    fn zoom(&self, level: f64) {
        self.view.set_zoom_level(level);
    }

    fn remember(&self) {
        let (width, height) = self.window.default_size();
        let settings = Settings { width, height, maximized: self.window.is_maximized(), zoom: self.view.zoom_level() };
        if settings != self.settings.replace(settings)
            && let Err(e) = settings.save(&self.settings_file)
        {
            glib::g_warning!("glaude-ai", "could not save the settings: {e}");
        }
    }

    pub fn sign_out_dialog(self: &Rc<Self>) -> adw::AlertDialog {
        let dialog = adw::AlertDialog::new(
            Some("Sign Out and Clear Data?"),
            Some("This removes your sign-in and all site data from this computer. Your chats stay in your account."),
        );
        dialog.add_responses(&[("cancel", "_Cancel"), ("clear", "_Sign Out")]);
        dialog.set_response_appearance("clear", adw::ResponseAppearance::Destructive);
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.connect_response(Some("clear"), move |_, _| with(&weak, |w| w.sign_out()));
        dialog
    }

    fn sign_out(self: &Rc<Self>) {
        let Some(data) = self.session.website_data_manager() else { return };
        // The bindings ask for a callback that can change threads; WebKit calls it on this one.
        let weak = glib::thread_guard::ThreadGuard::new(Rc::downgrade(self));
        let everything = glib::TimeSpan::from_seconds(0);
        data.clear(webkit::WebsiteDataTypes::all(), everything, gio::Cancellable::NONE, move |result| {
            with(weak.get_ref(), |w| match result {
                Ok(()) => w.open(w.host.site.home()),
                Err(_) => w.toasts.add_toast(adw::Toast::new("Could not clear the data")),
            });
        });
    }
}

/// Runs `f` if the window still exists.
fn with(window: &Weak<MainWindow>, f: impl FnOnce(&Rc<MainWindow>)) {
    if let Some(window) = window.upgrade() {
        f(&window);
    }
}

/// Restyles the site when the desktop's fonts or accent colour change.
fn follow_desktop_style(content: &webkit::UserContentManager) {
    let weak = content.downgrade();
    let update = move || {
        if let Some(content) = weak.upgrade() {
            web::apply_style(&content, &web::desktop_style());
        }
    };
    let manager = adw::StyleManager::default();
    manager.connect_accent_color_notify({
        let update = update.clone();
        move |_| update()
    });
    manager.connect_monospace_font_name_notify({
        let update = update.clone();
        move |_| update()
    });
    if let Some(settings) = gtk::Settings::default() {
        settings.connect_gtk_font_name_notify(move |_| update());
    }
}

fn button(icon: &str, tooltip: &str, action: &str) -> gtk::Button {
    gtk::Button::builder().icon_name(icon).tooltip_text(tooltip).action_name(action).build()
}

fn menu() -> gio::Menu {
    let zoom = gio::Menu::new();
    zoom.append(Some("Zoom _In"), Some("win.zoom-in"));
    zoom.append(Some("Zoom _Out"), Some("win.zoom-out"));
    zoom.append(Some("_Normal Size"), Some("win.zoom-reset"));
    let app = gio::Menu::new();
    app.append(Some("_Sign Out and Clear Data…"), Some("win.sign-out"));
    app.append(Some("_About Glaude.AI"), Some("win.about"));
    let menu = gio::Menu::new();
    menu.append_section(None, &zoom);
    menu.append_section(None, &app);
    menu
}

pub fn about() -> adw::AboutDialog {
    adw::AboutDialog::builder()
        .application_name(APP_NAME)
        .application_icon(APP_ID)
        .version(env!("CARGO_PKG_VERSION"))
        .developer_name("Dennis Damen")
        .comments("claude.ai in a GNOME window.\n\nUnofficial: not affiliated with or endorsed by Anthropic. Claude is a trademark of Anthropic.")
        .website("https://github.com/dmdamen/GnomeAppGlaudeAi")
        .license_type(gtk::License::Gpl20Only)
        .build()
}
