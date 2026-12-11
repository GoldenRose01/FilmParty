//! FilmParty Browser: finestra con barra degli strumenti e pagina dei servizi di streaming.
//! Il browser comanda solo il lettore ufficiale della pagina, come l'estensione.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod deeplink;
mod nav;
mod net;
mod session;
mod shared;

use std::sync::Arc;

use tauri::webview::WebviewBuilder;
use tauri::window::WindowBuilder;
use tauri::{Emitter, LogicalPosition, LogicalSize, Manager, Rect, WebviewUrl, WindowEvent};
use tauri_plugin_deep_link::DeepLinkExt;

use shared::{CONTENT_LABEL, DEEP_LINK_EVENT, Shared};

const TOOLBAR_HEIGHT: f64 = 48.0;
const HOME: &str = "https://www.youtube.com/";
/// Server di default, impostato in build con la variabile `FILMPARTY_SERVER_URL`.
/// Per lo sviluppo si può sovrascrivere a runtime con la stessa variabile d'ambiente.
const BUILD_SERVER: Option<&str> = option_env!("FILMPARTY_SERVER_URL");
const LOCAL_SERVER: &str = "ws://localhost:8080/ws";
/// Script iniettato nelle pagine dei servizi: adapter condivisi con l'estensione più lo shim.
const PAGE_INIT: &str = concat!(
    include_str!("../../../extension/content/adapters/youtube.js"),
    include_str!("../../../extension/content/adapters/netflix.js"),
    include_str!("../../../extension/content/adapters/prime.js"),
    include_str!("../../../extension/content/adapters/disney.js"),
    include_str!("../../../extension/content/adapters/max.js"),
    include_str!("../../../extension/content/adapters/crunchyroll.js"),
    include_str!("../../ui/page-shim.js"),
);

fn server_url() -> String {
    std::env::var("FILMPARTY_SERVER")
        .ok()
        .or_else(|| BUILD_SERVER.map(str::to_string))
        .unwrap_or_else(|| LOCAL_SERVER.to_string())
}

fn main() {
    tauri::Builder::default()
        // Un secondo avvio dal link di invito passa il codice alla finestra già aperta.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(window) = app.get_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
            if let Some(code) = deeplink::find_in_args(&args) {
                let _ = app.emit(DEEP_LINK_EVENT, code);
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .setup(|app| {
            let url = server_url();
            let shared = Arc::new(Shared::new(app.handle().clone(), url.clone()));
            app.manage(shared.clone());

            // Registra filmparty:// per l'utente corrente (HKCU, senza privilegi).
            #[cfg(windows)]
            let _ = app.deep_link().register("filmparty");

            let handle = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                for url in event.urls() {
                    if let Some(code) = deeplink::parse_join_link(url.as_str()) {
                        let _ = handle.emit(DEEP_LINK_EVENT, code);
                    }
                }
            });

            tauri::async_runtime::spawn(net::run(shared.clone(), url));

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
            commands::invite_link,
            commands::navigate,
            commands::content_back,
            commands::content_forward,
            commands::content_reload,
            commands::page_event,
        ])
        .run(tauri::generate_context!())
        .expect("errore nell'avvio di FilmParty Browser");
}
