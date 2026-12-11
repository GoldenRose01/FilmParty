//! Controllo delle URL che la pagina dei contenuti può aprire.
//! Solo HTTPS verso i servizi di streaming e i domini di accesso necessari.

use tauri::Url;

/// Host consentiti in modo esatto.
const EXACT_HOSTS: &[&str] = &[
    "www.youtube.com",
    "youtube.com",
    "www.netflix.com",
    "netflix.com",
    "www.disneyplus.com",
    "disneyplus.com",
    "play.max.com",
    "www.crunchyroll.com",
    "crunchyroll.com",
    // Accesso Google usato da YouTube.
    "accounts.google.com",
];

/// Domini consentiti con sottodominio libero.
const SUFFIX_HOSTS: &[&str] = &["primevideo.com"];

/// Pagine Amazon consentite: solo Prime Video e il suo accesso.
const AMAZON_PATHS: &[&str] = &["/gp/video", "/ap/"];

pub fn is_allowed(url: &Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    if EXACT_HOSTS.contains(&host) {
        return true;
    }
    if SUFFIX_HOSTS
        .iter()
        .any(|s| host == *s || host.ends_with(&format!(".{s}")))
    {
        return true;
    }
    if host.starts_with("www.amazon.") {
        return AMAZON_PATHS.iter().any(|p| url.path().starts_with(p));
    }
    false
}

/// Normalizza ciò che l'utente digita nella barra: aggiunge https se manca.
pub fn parse_user_input(input: &str) -> Option<Url> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    Url::parse(&with_scheme).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn streaming_services_are_allowed() {
        assert!(is_allowed(&u("https://www.youtube.com/watch?v=abc")));
        assert!(is_allowed(&u("https://www.netflix.com/watch/1")));
        assert!(is_allowed(&u("https://www.primevideo.com/detail/x")));
        assert!(is_allowed(&u("https://app.primevideo.com/")));
        assert!(is_allowed(&u("https://www.disneyplus.com/")));
        assert!(is_allowed(&u("https://play.max.com/")));
        assert!(is_allowed(&u("https://www.crunchyroll.com/watch/x")));
    }

    #[test]
    fn amazon_only_video_and_login_paths() {
        assert!(is_allowed(&u("https://www.amazon.it/gp/video/detail/x")));
        assert!(is_allowed(&u("https://www.amazon.com/ap/signin")));
        assert!(!is_allowed(&u("https://www.amazon.it/s?k=tv")));
    }

    #[test]
    fn other_sites_and_plain_http_are_refused() {
        assert!(!is_allowed(&u("https://example.com/")));
        assert!(!is_allowed(&u("https://www.youtube.com.evil.example/")));
        assert!(!is_allowed(&u("http://www.youtube.com/")));
        assert!(!is_allowed(&u("https://notprimevideo.com.example/")));
    }

    #[test]
    fn user_input_gets_https_when_missing() {
        assert_eq!(
            parse_user_input("youtube.com").unwrap().as_str(),
            "https://youtube.com/"
        );
        assert!(parse_user_input("   ").is_none());
    }
}
