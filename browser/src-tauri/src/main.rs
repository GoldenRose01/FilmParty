//! FilmParty Browser: finestra con barra degli strumenti e pagina dei servizi di streaming.
//! Il browser comanda solo il lettore ufficiale della pagina, come l'estensione.

mod commands;
mod nav;
mod net;
mod session;
mod shared;

use std::sync::Arc;

use tauri::webview::WebviewBuilder;
use tauri::window::WindowBuilder;
use tauri::{LogicalPosition, LogicalSize, Manager, Rect, WebviewUrl, WindowEvent};

use shared::{CONTENT_LABEL, Shared};

const TOOLBAR_HEIGHT: f64 = 48.0;
const HOME: &str = "https://www.youtube.com/";
const DEFAULT_SERVER: &str = "ws://localhost:8080/ws";
/// Script iniettato nelle pagine dei servizi: adapter condivisi con l'estensione
/// più lo shim che collega il lettore al browser.
const PAGE_INIT: &str = concat!(
    include_str!("../../../extension/content/adapters/youtube.js"),
    include_str!("../../../extension/content/adapters/netflix.js"),
    include_str!("../../../extension/content/adapters/prime.js"),
    include_str!("../../../extension/content/adapters/disney.js"),
    include_str!("../../../extension/content/adapters/max.js"),
    include_str!("../../../extension/content/adapters/crunchyroll.js"),
    include_str!("../../ui/page-shim.js"),
);

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let shared = Arc::new(Shared::new(app.handle().clone()));
            app.manage(shared.clone());

            let server =
                std::env::var("FILMPARTY_SERVER").unwrap_or_else(|_| DEFAULT_SERVER.into());
            tauri::async_runtime::spawn(net::run(shared.clone(), server));

            let window = WindowBuilder::new(app, "main")
                .title("FilmParty")
                .inner_size(1280.0, 800.0)
                .build()?;

            let toolbar = WebviewBuilder::new("toolbar", WebviewUrl::App("index.html".into()));
            window.add_child(
                toolbar,
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(1280.0, TOOLBAR_HEIGHT),
            )?;

            let home = HOME.parse().expect("URL di partenza non valida");
            let content = WebviewBuilder::new(CONTENT_LABEL, WebviewUrl::External(home))
                .initialization_script(PAGE_INIT)
                .on_navigation(nav::is_allowed);
            window.add_child(
                content,
                LogicalPosition::new(0.0, TOOLBAR_HEIGHT),
                LogicalSize::new(1280.0, 800.0 - TOOLBAR_HEIGHT),
            )?;

            // Le due WebView devono occupare la finestra anche dopo un ridimensionamento.
            let handle = app.handle().clone();
            window.on_window_event(move |event| {
                if let WindowEvent::Resized(size) = event {
                    let Some(main) = handle.get_window("main") else {
                        return;
                    };
                    let scale = main.scale_factor().unwrap_or(1.0);
                    let logical = size.to_logical::<f64>(scale);
                    if let Some(tb) = handle.get_webview("toolbar") {
                        let _ = tb.set_bounds(Rect {
                            position: LogicalPosition::new(0.0, 0.0).into(),
                            size: LogicalSize::new(logical.width, TOOLBAR_HEIGHT).into(),
                        });
                    }
                    if let Some(ct) = handle.get_webview(CONTENT_LABEL) {
                        let _ = ct.set_bounds(Rect {
                            position: LogicalPosition::new(0.0, TOOLBAR_HEIGHT).into(),
                            size: LogicalSize::new(
                                logical.width,
                                (logical.height - TOOLBAR_HEIGHT).max(1.0),
                            )
                            .into(),
                        });
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::room_create,
            commands::room_join,
            commands::room_leave,
            commands::room_status,
            commands::navigate,
            commands::content_back,
            commands::content_forward,
            commands::content_reload,
            commands::page_event,
        ])
        .run(tauri::generate_context!())
        .expect("errore nell'avvio di FilmParty Browser");
}
