//! Renders the window with a demo page to `docs/`. Run with `./dev.sh screenshots`.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use adw::prelude::*;
use glaude_ai::window::{Context, MainWindow};
use glaude_ai_core::site::Site;
use gtk::glib;
use webkit::prelude::*;

fn main() {
    adw::init().unwrap();
    let dark = std::env::args().any(|a| a == "--dark");
    if dark {
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    }
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let home = format!("http://{}/", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let _ = stream.read(&mut [0; 4096]);
            let page = include_str!("demo.html");
            let head =
                format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}", page.len());
            let _ = write!(stream, "{head}\r\nConnection: close\r\n\r\n{page}");
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let w = MainWindow::new(Context {
        site: Site::new(&home).unwrap(),
        data: dir.path().join("data"),
        cache: dir.path().join("cache"),
        settings_file: dir.path().join("settings"),
        downloads: dir.path().into(),
        open_outside: Box::new(|_| {}),
    });
    w.window.set_default_size(960, 640);
    w.window.present();
    let ctx = glib::MainContext::default();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) || w.view.is_loading() {
        ctx.iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    let (width, height) = (w.window.width(), w.window.height());
    let snapshot = gtk::Snapshot::new();
    gtk::WidgetPaintable::new(Some(&w.window)).snapshot(&snapshot, width.into(), height.into());
    let texture = w.window.renderer().unwrap().render_texture(snapshot.to_node().unwrap(), None);
    let path = if dark { "docs/screenshot-dark.png" } else { "docs/screenshot-light.png" };
    texture.save_to_png(path).unwrap();
    println!("{path}");
}
