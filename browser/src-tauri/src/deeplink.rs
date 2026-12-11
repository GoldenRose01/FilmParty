//! Link `filmparty://join/CODICE` e link di invito `https://<host>/r/CODICE`.

use filmparty_core::model::{CODE_ALPHABET, CODE_LEN};
use tauri::Url;

/// Estrae il codice da `filmparty://join/CODICE`. Respinge altri schemi, percorsi e codici malformati.
pub fn parse_join_link(input: &str) -> Option<String> {
    let url = Url::parse(input.trim()).ok()?;
    if url.scheme() != "filmparty" || url.host_str() != Some("join") {
        return None;
    }
    let code = url.path().trim_start_matches('/');
    is_valid_code(code).then(|| code.to_string())
}

/// Cerca un link FilmParty tra gli argomenti della riga di comando (secondo avvio dal link).
pub fn find_in_args(args: &[String]) -> Option<String> {
    args.iter().find_map(|a| parse_join_link(a))
}

/// Link di invito pubblico per una stanza, a partire dall'URL WebSocket del server.
/// `wss://host/ws` + `ABC234` → `https://host/r/ABC234`.
pub fn invite_link(ws_url: &str, code: &str) -> Option<String> {
    if !is_valid_code(code) {
        return None;
    }
    let mut url = Url::parse(ws_url).ok()?;
    let scheme = match url.scheme() {
        "wss" => "https",
        "ws" => "http",
        _ => return None,
    };
    url.set_scheme(scheme).ok()?;
    url.set_path(&format!("/r/{code}"));
    url.set_query(None);
    Some(url.to_string())
}

fn is_valid_code(code: &str) -> bool {
    code.len() == CODE_LEN && code.bytes().all(|b| CODE_ALPHABET.contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_join_link() {
        assert_eq!(
            parse_join_link("filmparty://join/ABC234").as_deref(),
            Some("ABC234")
        );
    }

    #[test]
    fn rejects_wrong_scheme_path_or_code() {
        assert_eq!(parse_join_link("https://join/ABC234"), None);
        assert_eq!(parse_join_link("filmparty://leave/ABC234"), None);
        assert_eq!(parse_join_link("filmparty://join/abc234"), None);
        assert_eq!(parse_join_link("filmparty://join/ABC23"), None);
        assert_eq!(parse_join_link("filmparty://join/ABC234/extra"), None);
        assert_eq!(parse_join_link("non un url"), None);
    }

    #[test]
    fn finds_link_among_arguments() {
        let args = vec![
            "filmparty-browser.exe".to_string(),
            "filmparty://join/ZZ23AB".to_string(),
        ];
        assert_eq!(find_in_args(&args).as_deref(), Some("ZZ23AB"));
        assert_eq!(find_in_args(&["x.exe".to_string()]), None);
    }

    #[test]
    fn builds_https_invite_from_websocket_url() {
        assert_eq!(
            invite_link("wss://party.fly.dev/ws", "ABC234").as_deref(),
            Some("https://party.fly.dev/r/ABC234")
        );
        assert_eq!(
            invite_link("ws://127.0.0.1:8080/ws", "ABC234").as_deref(),
            Some("http://127.0.0.1:8080/r/ABC234")
        );
    }

    #[test]
    fn invite_refuses_bad_scheme_or_code() {
        assert_eq!(invite_link("https://party.fly.dev/ws", "ABC234"), None);
        assert_eq!(invite_link("wss://party.fly.dev/ws", "<x>"), None);
    }
}
