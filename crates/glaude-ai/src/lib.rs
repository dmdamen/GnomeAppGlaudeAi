//! The GTK side of Glaude.AI: a libadwaita window around claude.ai in WebKitGTK. Decisions
//! are made in `glaude-ai-core`; this crate wires them to widgets.

pub mod application;
pub mod web;
pub mod window;

pub const APP_ID: &str = "io.github.dmdamen.GlaudeAi";
pub const APP_NAME: &str = "Glaude.AI";
