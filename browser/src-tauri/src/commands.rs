//! Comandi Tauri invocati dalla barra degli strumenti e dalla pagina dei contenuti.

use std::sync::Arc;
use std::time::Instant;

use tauri::{State, Url};

use crate::nav;
use crate::session::{PageEvent, StatusView, now_ms};
use crate::shared::{CONTENT_LABEL, Shared};
use tauri::Manager;

type SharedState<'a> = State<'a, Arc<Shared>>;

#[tauri::command]
pub fn room_create(state: SharedState, name: String) -> Result<(), String> {
    let effects = state.session().request_create(&name);
    state.run(effects);
    Ok(())
}

#[tauri::command]
pub fn room_join(state: SharedState, code: String, name: String) -> Result<(), String> {
    let effects = state.session().request_join(&code, &name);
    state.run(effects);
    Ok(())
}

#[tauri::command]
pub fn room_leave(state: SharedState) -> Result<(), String> {
    let effects = state.session().request_leave();
    state.run(effects);
    Ok(())
}

#[tauri::command]
pub fn room_status(state: SharedState) -> StatusView {
    state.session().status()
}

/// Link di invito della stanza corrente, o `None` se non si è in stanza.
#[tauri::command]
pub fn invite_link(state: SharedState) -> Option<String> {
    let code = state.session().status().room?.code;
    crate::deeplink::invite_link(&state.server_url, &code)
}

#[tauri::command]
pub fn navigate(state: SharedState, input: String) -> Result<(), String> {
    let url: Url = nav::parse_user_input(&input).ok_or("indirizzo non valido")?;
    if !nav::is_allowed(&url) {
        return Err("sito non consentito".into());
    }
    let content = state
        .app
        .get_webview(CONTENT_LABEL)
        .ok_or("pagina dei contenuti non disponibile")?;
    content.navigate(url).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn content_back(state: SharedState) -> Result<(), String> {
    eval_content(&state, "history.back()")
}

#[tauri::command]
pub fn content_forward(state: SharedState) -> Result<(), String> {
    eval_content(&state, "history.forward()")
}

#[tauri::command]
pub fn content_reload(state: SharedState) -> Result<(), String> {
    eval_content(&state, "location.reload()")
}

fn eval_content(state: &SharedState, js: &str) -> Result<(), String> {
    let content = state
        .app
        .get_webview(CONTENT_LABEL)
        .ok_or("pagina dei contenuti non disponibile")?;
    content.eval(js).map_err(|e| e.to_string())
}

/// Evento dal lettore della pagina (play, pausa, seek, heartbeat...).
#[tauri::command]
pub fn page_event(state: SharedState, event: PageEvent) -> Result<(), String> {
    let effects = state
        .session()
        .on_page_event(event, Instant::now(), now_ms());
    state.run(effects);
    Ok(())
}
