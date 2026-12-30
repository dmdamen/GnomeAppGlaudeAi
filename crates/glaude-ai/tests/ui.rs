//! UI tests, run against a headless Wayland compositor and a small local web server (see
//! `./dev.sh`), never against claude.ai. GTK must stay on one thread, so this has its own
//! harness. An argument runs only the tests whose name contains it.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use glaude_ai::web::{desktop_style, microphone_dialog};
use glaude_ai::window::{Context, MainWindow, about};
use glaude_ai_core::settings::Settings;
use glaude_ai_core::site::Site;
use gtk::glib;
use webkit::prelude::*;

const PAGE: &str = r#"<!doctype html><html class="cds-root" data-mode="light"><title>Papaya - Claude</title>
<body style="font-family: var(--cds-font-sans); background: var(--cds-surface-1)">
<a id="outside" href="https://example.com/x">x</a>
<a id="blank" href="https://example.com/blank" target="_blank">x</a>
<a id="bad" href="claude://x">x</a>
<a id="inside" href="/chat">x</a>
<a id="popup" href="/popup" target="_blank">x</a>
<a id="file" href="/file">x</a>"#;

fn answer(stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut line = String::new();
    while reader.read_line(&mut line)? > 2 {
        line.clear();
    }
    let path = first.split(' ').nth(1).unwrap_or("/");
    let (head, body) = match path {
        "/file" => ("200 OK\r\nContent-Disposition: attachment; filename=\"note.txt\"", "papaya"),
        "/broken" => {
            let head = "HTTP/1.1 200 OK\r\nContent-Disposition: attachment; filename=\"b.txt\"\r\nContent-Length: 999\r\n\r\nx";
            return (&stream).write_all(head.as_bytes());
        }
        "/popup" => ("200 OK", "<title>Popup</title><body>popup"),
        "/away" => (
            "200 OK",
            "<script>location.href = location.href.replace('127.0.0.1', 'localhost').replace('away', 'sso')</script>",
        ),
        "/pushy" => (
            "200 OK",
            "<title>Pushy</title><a id=a href='https://example.com/link'>x</a><script>a.click(); location.href = 'mailto:a@example.com'</script>",
        ),
        "/embedded" => ("200 OK", "<script>document.hasStorageAccess().then(a => parent.postMessage(a, '*'))</script>"),
        "/sso" => ("200 OK", "<title>Company login</title>"),
        _ => ("200 OK", PAGE),
    };
    let kind = if path == "/file" { "text/plain" } else { "text/html" };
    let cookie = "Set-Cookie: session=1; Max-Age=9999";
    write!(
        &stream,
        "HTTP/1.1 {head}\r\nContent-Type: {kind}\r\n{cookie}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn serve(listener: TcpListener) {
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || answer(stream));
        }
    });
}

struct Env {
    dir: tempfile::TempDir,
    home: String,
    opened: Rc<RefCell<Vec<String>>>,
}

impl Env {
    fn new() -> Env {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let env = Env::at(listener.local_addr().unwrap().port());
        serve(listener);
        env
    }

    fn at(port: u16) -> Env {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("downloads")).unwrap();
        Env { dir, home: format!("http://127.0.0.1:{port}/"), opened: Rc::default() }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn window(&self) -> Rc<MainWindow> {
        let opened = self.opened.clone();
        let w = MainWindow::new(Context {
            site: Site::new(&self.home).unwrap(),
            data: self.path("data"),
            cache: self.path("cache"),
            settings_file: self.path("config/settings"),
            downloads: self.path("downloads"),
            open_outside: Box::new(move |a| opened.borrow_mut().push(a.to_string())),
        });
        w.window.present();
        w
    }

    fn loaded(&self) -> Rc<MainWindow> {
        let w = self.window();
        wait_until("the page", || w.title.title() == "Papaya" && !w.view.is_loading());
        w
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let ctx = glib::MainContext::default();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        ctx.iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn settle() {
    let end = Instant::now() + Duration::from_millis(300);
    wait_until("time to pass", || Instant::now() > end);
}

fn js(w: &MainWindow, script: &str) -> String {
    let out = Rc::new(RefCell::new(None));
    w.view.evaluate_javascript(script, None, None, gtk::gio::Cancellable::NONE, {
        let out = out.clone();
        move |r| *out.borrow_mut() = Some(r.map(|v| v.to_str().to_string()).unwrap_or_else(|e| format!("error: {e}")))
    });
    wait_until("a script", || out.borrow().is_some());
    out.take().unwrap()
}

fn click(w: &MainWindow, id: &str) {
    js(w, &format!("document.getElementById('{id}').click()"));
}

fn act(w: &MainWindow, action: &str) {
    WidgetExt::activate_action(&w.window, &format!("win.{action}"), None).unwrap();
}

fn address(w: &MainWindow) -> String {
    w.view.uri().unwrap_or_default().into()
}

fn visible(w: &MainWindow) -> String {
    w.stack.visible_child_name().unwrap().into()
}

fn windows() -> usize {
    gtk::Window::list_toplevels().iter().filter(|w| w.is_visible()).count()
}

/// The titles of all toasts under `widget`.
fn labels(widget: &impl IsA<gtk::Widget>) -> Vec<String> {
    let mut found = Vec::new();
    let mut child = widget.first_child();
    while let Some(c) = child {
        found.extend(c.downcast_ref::<gtk::Label>().map(|l| l.label().to_string()));
        found.extend(labels(&c));
        child = c.next_sibling();
    }
    found
}

fn has_label(w: &MainWindow, text: &str) -> bool {
    labels(&w.toasts).iter().any(|l| l == text)
}

fn shows_the_site_with_its_title() {
    let env = Env::new();
    let w = env.loaded();
    assert_eq!(visible(&w), "site");
    assert_eq!(w.title.subtitle(), "");
    assert_eq!(address(&w), env.home);
    w.window.close();
}

fn page_wears_the_desktop_style() {
    let env = Env::new();
    let w = env.loaded();
    let font = js(&w, "getComputedStyle(document.body).fontFamily");
    assert!(font.contains(&desktop_style().font) && !desktop_style().font.is_empty(), "{font}");
    assert_eq!(js(&w, "getComputedStyle(document.body).backgroundColor"), "rgb(250, 250, 251)");
    assert!(!desktop_style().mono_font.is_empty());
    let accent = "getComputedStyle(document.documentElement).getPropertyValue('--cds-fill-accent')";
    assert_eq!(js(&w, accent), desktop_style().accent);
    w.window.close();
}

fn page_follows_font_changes_and_dark_mode() {
    let env = Env::new();
    let w = env.loaded();
    let settings = gtk::Settings::default().unwrap();
    let before = settings.gtk_font_name();
    settings.set_gtk_font_name(Some("Serif 11"));
    let font = "getComputedStyle(document.body).fontFamily";
    wait_until("the new font", || js(&w, font).starts_with("Serif") || js(&w, font).starts_with("\"Serif\""));
    settings.set_gtk_font_name(before.as_deref());
    let manager = adw::StyleManager::default();
    let dark = "String(matchMedia('(prefers-color-scheme: dark)').matches)";
    assert_eq!(js(&w, dark), "false");
    manager.set_color_scheme(adw::ColorScheme::ForceDark);
    wait_until("dark mode", || js(&w, dark) == "true");
    manager.set_color_scheme(adw::ColorScheme::Default);
    w.window.close();
}

fn other_sites_open_in_the_browser() {
    let env = Env::new();
    let w = env.loaded();
    click(&w, "outside");
    wait_until("the link", || env.opened.borrow().len() == 1);
    click(&w, "bad");
    settle();
    assert_eq!(*env.opened.borrow(), ["https://example.com/x"]);
    assert_eq!(address(&w), env.home);
    assert_eq!(windows(), 1);
    w.window.close();
}

fn a_page_cannot_open_the_browser_without_a_click() {
    let env = Env::new();
    let w = env.loaded();
    for page in ["pushy#1", "pushy#2"] {
        w.view.load_uri(&format!("{}{page}", env.home));
        wait_until("the page", || w.title.title() == "Pushy");
        settle();
    }
    assert!(env.opened.borrow().is_empty(), "{:?}", env.opened.borrow());
    w.window.close();
}

/// Every widget of type `T` under `widget`.
fn all<T: IsA<gtk::Widget>>(widget: &impl IsA<gtk::Widget>) -> Vec<T> {
    let mut found = Vec::new();
    let mut child = widget.first_child();
    while let Some(c) = child {
        found.extend(c.downcast_ref::<T>().cloned());
        found.extend(all(&c));
        child = c.next_sibling();
    }
    found
}

fn menu_actions(menu: &gtk::gio::MenuModel) -> Vec<String> {
    let mut found = Vec::new();
    for i in 0..menu.n_items() {
        found.extend(menu.item_attribute_value(i, "action", None).and_then(|v| v.get::<String>()));
        found.extend(menu.item_link(i, "section").iter().flat_map(menu_actions));
    }
    found
}

fn the_header_offers_every_action() {
    let env = Env::new();
    let w = env.loaded();
    let mut offered = Vec::new();
    for button in all::<gtk::Button>(&w.window) {
        if let Some(action) = button.action_name().filter(|a| a.starts_with("win.")) {
            assert!(button.tooltip_text().is_some() && button.icon_name().is_some(), "{action}");
            offered.push(action.to_string());
        }
    }
    offered.sort();
    assert_eq!(offered, ["win.back", "win.new-chat", "win.reload"]);
    let menus: Vec<_> = all::<gtk::MenuButton>(&w.window).iter().filter_map(|b| b.menu_model()).collect();
    let offered: Vec<_> = menus.iter().flat_map(menu_actions).collect();
    assert_eq!(offered, ["win.zoom-in", "win.zoom-out", "win.zoom-reset", "win.sign-out", "win.about"]);
    for action in offered {
        assert!(w.window.lookup_action(action.trim_start_matches("win.")).is_some(), "{action}");
    }
    w.window.close();
}

fn links_within_the_site_stay_and_back_returns() {
    let env = Env::new();
    let w = env.loaded();
    let back = w.window.lookup_action("back").unwrap();
    assert!(!back.is_enabled());
    act(&w, "new-chat");
    wait_until("the new chat", || address(&w).ends_with("/new") && back.is_enabled());
    wait_until("the page", || !w.view.is_loading());
    act(&w, "back");
    wait_until("the first page", || address(&w) == env.home);
    wait_until("the page", || !w.view.is_loading());
    click(&w, "inside");
    wait_until("the chat", || address(&w).ends_with("/chat"));
    assert!(env.opened.borrow().is_empty());
    w.window.close();
}

fn a_foreign_page_shows_its_host() {
    let env = Env::new();
    let w = env.loaded();
    w.view.load_uri(&format!("{}away", env.home));
    wait_until("the login page", || w.title.title() == "Company login");
    assert_eq!(w.title.subtitle(), "localhost");
    w.window.close();
}

fn embedded_content_may_keep_cookies() {
    let env = Env::new();
    let w = env.loaded();
    // Artifacts come from another domain than the site; here that is localhost. Real cookies
    // in such a frame need HTTPS, so the page asks whether it may have them.
    let frame = format!("{}embedded", env.home.replace("127.0.0.1", "localhost"));
    js(
        &w,
        &format!(
            "addEventListener('message', e => window.said = e.data);
             document.body.append(Object.assign(document.createElement('iframe'), {{src: '{frame}'}})); ''"
        ),
    );
    wait_until("the frame", || js(&w, "String(window.said)") != "undefined");
    assert_eq!(js(&w, "String(window.said)"), "true");
    w.window.close();
}

fn site_popups_get_a_window() {
    let env = Env::new();
    let w = env.loaded();
    // A script needs no click for this in tests only.
    WebViewExt::settings(&w.view).unwrap().set_javascript_can_open_windows_automatically(true);
    js(&w, "window.pop = window.open('/popup'); ''");
    wait_until("the popup", || windows() == 2);
    js(&w, "window.pop.close(); ''");
    wait_until("the popup to close", || windows() == 1);
    js(&w, "window.open('https://example.com/'); ''");
    settle();
    assert_eq!(windows(), 1);
    // Sites open an empty window first and send it to the sign-in page later.
    js(&w, "window.pop = window.open(); ''");
    wait_until("the empty popup", || windows() == 2);
    js(&w, "window.pop.close(); ''");
    wait_until("the empty popup to close", || windows() == 1);
    w.window.close();
}

fn downloads_are_saved_and_announced() {
    let env = Env::new();
    let w = env.loaded();
    click(&w, "file");
    wait_until("the toast", || has_label(&w, "Saved “note.txt”"));
    assert_eq!(std::fs::read_to_string(env.path("downloads/note.txt")).unwrap(), "papaya");
    assert!(has_label(&w, "Show in Files"));
    assert_eq!(visible(&w), "site");
    w.window.close();
}

fn a_failed_download_says_so() {
    let env = Env::new();
    let w = env.loaded();
    w.view.load_uri(&format!("{}broken", env.home));
    wait_until("the toast", || has_label(&w, "Download failed"));
    settle();
    assert!(!has_label(&w, "Saved “b.txt”"));
    w.window.close();
}

fn offline_page_recovers_with_retry() {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let env = Env::at(port);
    let w = env.window();
    wait_until("the problem page", || visible(&w) == "problem");
    assert_eq!(w.problem.title(), "Can’t Reach Claude");
    serve(TcpListener::bind(("127.0.0.1", port)).unwrap());
    w.retry.emit_clicked();
    wait_until("the site", || visible(&w) == "site" && w.title.title() == "Papaya");
    w.window.close();
}

fn a_crashed_page_can_be_reloaded() {
    let env = Env::new();
    let w = env.loaded();
    w.view.terminate_web_process();
    wait_until("the problem page", || visible(&w) == "problem");
    assert_eq!(w.problem.title(), "The Page Crashed");
    act(&w, "reload");
    wait_until("the site", || visible(&w) == "site" && !w.view.is_loading());
    // Without a failure, reload loads the same page again.
    js(&w, "window.mark = 1; ''");
    act(&w, "reload");
    wait_until("a fresh page", || js(&w, "String(window.mark)") == "undefined");
    w.window.close();
}

fn zoom_and_size_are_remembered() {
    let env = Env::new();
    let w = env.loaded();
    act(&w, "zoom-in");
    act(&w, "zoom-in");
    assert_eq!(w.view.zoom_level(), 1.2);
    act(&w, "zoom-out");
    assert_eq!(w.view.zoom_level(), 1.1);
    w.window.set_default_size(700, 600);
    settle();
    w.window.close();
    assert_eq!(
        Settings::load(&env.path("config/settings")),
        Settings { width: 700, height: 600, maximized: false, zoom: 1.1 }
    );
    let w = env.window();
    assert_eq!(w.window.default_size(), (700, 600));
    assert_eq!(w.view.zoom_level(), 1.1);
    act(&w, "zoom-reset");
    assert_eq!(w.view.zoom_level(), 1.0);
    w.window.close();
}

fn signing_out_clears_the_session() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new();
    let w = env.loaded();
    let mode = std::fs::metadata(env.path("data")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    js(&w, "localStorage.setItem('k', 'v'); ''");
    act(&w, "new-chat");
    wait_until("the new chat", || address(&w).ends_with("/new") && !w.view.is_loading());
    assert_eq!(js(&w, "localStorage.getItem('k')"), "v");
    act(&w, "sign-out");
    let dialog = w.window.visible_dialog().and_downcast::<adw::AlertDialog>().expect("a question first");
    assert_eq!(dialog.close_response(), "cancel");
    dialog.emit_by_name_with_details::<()>("response", glib::Quark::from_str("clear"), &[&"clear"]);
    wait_until("the start page", || address(&w) == env.home && !w.view.is_loading());
    assert_eq!(js(&w, "String(localStorage.getItem('k'))"), "null");
    w.window.close();
}

fn permissions_need_an_answer() {
    let env = Env::new();
    let w = env.loaded();
    // There is no microphone where the tests run.
    WebViewExt::settings(&w.view).unwrap().set_enable_mock_capture_devices(true);
    js(&w, "navigator.mediaDevices.getUserMedia({audio: true}).catch(e => document.title = e.name); ''");
    wait_until("the question", || w.window.visible_dialog().is_some());
    w.window.visible_dialog().unwrap().close();
    wait_until("the refusal", || w.title.title() == "NotAllowedError");
    js(&w, "navigator.geolocation.getCurrentPosition(() => {}, e => document.title = 'no ' + e.code); ''");
    wait_until("the refusal", || w.title.title() == "no 1");
    assert_eq!(js(&w, "Notification.permission"), "granted");
    assert_eq!(microphone_dialog().close_response(), "deny");
    w.window.close();
}

fn about_says_it_is_unofficial() {
    assert!(about().comments().contains("Unofficial"));
    let env = Env::new();
    let w = env.loaded();
    act(&w, "about");
    assert!(w.window.visible_dialog().is_some_and(|d| d.is::<adw::AboutDialog>()));
    w.window.close();
}

fn the_application_has_one_window() {
    let env = Rc::new(Env::new());
    let app = glaude_ai::application::build({
        let env = env.clone();
        Box::new(move || Context {
            site: Site::new(&env.home).unwrap(),
            data: env.path("data"),
            cache: env.path("cache"),
            settings_file: env.path("settings"),
            downloads: env.path("downloads"),
            open_outside: Box::new(|_| {}),
        })
    });
    app.set_flags(gtk::gio::ApplicationFlags::NON_UNIQUE);
    app.register(gtk::gio::Cancellable::NONE).unwrap();
    app.activate();
    app.activate();
    assert_eq!(app.windows().len(), 1);
    assert_eq!(app.accels_for_action("win.new-chat"), ["<Control>n"]);
    app.active_window().unwrap().close();
    wait_until("the window to close", || app.windows().is_empty());
}

fn the_system_context_uses_the_users_folders() {
    let ctx = Context::system();
    assert_eq!(ctx.site.home(), "https://claude.ai/");
    assert_eq!(ctx.data, glib::user_data_dir().join("glaude-ai"));
    assert_eq!(ctx.cache, glib::user_cache_dir().join("glaude-ai"));
    assert_eq!(ctx.settings_file, glib::user_config_dir().join("glaude-ai/settings"));
}

fn main() {
    let filter = std::env::args().skip(1).find(|a| !a.starts_with('-')).unwrap_or_default();
    adw::init().unwrap();
    macro_rules! run {
        ($($test:ident),* $(,)?) => {$(
            if stringify!($test).contains(&filter) {
                println!("test {}", stringify!($test));
                $test();
            }
        )*};
    }
    run!(
        shows_the_site_with_its_title,
        page_wears_the_desktop_style,
        page_follows_font_changes_and_dark_mode,
        other_sites_open_in_the_browser,
        a_page_cannot_open_the_browser_without_a_click,
        the_header_offers_every_action,
        links_within_the_site_stay_and_back_returns,
        a_foreign_page_shows_its_host,
        embedded_content_may_keep_cookies,
        site_popups_get_a_window,
        downloads_are_saved_and_announced,
        a_failed_download_says_so,
        offline_page_recovers_with_retry,
        a_crashed_page_can_be_reloaded,
        zoom_and_size_are_remembered,
        signing_out_clears_the_session,
        permissions_need_an_answer,
        about_says_it_is_unofficial,
        the_application_has_one_window,
        the_system_context_uses_the_users_folders,
    );
    println!("all UI tests passed");
}
