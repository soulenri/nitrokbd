mod ventana;

use adw::prelude::*;
use gtk::glib;

const ID: &str = "local.nitrokbd.Gui";

fn main() -> glib::ExitCode {
    if let Err(e) = nitrokbd::control::rechazar_root() {
        eprintln!("nitrokbd-gui: {e}");
        return glib::ExitCode::FAILURE;
    }
    let app = adw::Application::builder().application_id(ID).build();
    app.connect_activate(|app| match app.active_window() {
        Some(abierta) => abierta.present(),
        None => ventana::Ventana::abrir(app).present(),
    });
    app.run()
}
