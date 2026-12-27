fn main() -> gtk::glib::ExitCode {
    use gtk::prelude::*;
    glaude_ai::application::build(Box::new(glaude_ai::window::Context::system)).run()
}
