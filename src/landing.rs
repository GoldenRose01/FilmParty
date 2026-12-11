//! Pagina di apertura del link di invito: `GET /r/{codice}`.
//! Prova ad aprire l'app con `filmparty://join/{codice}`; se non c'è, mostra come scaricarla.

use crate::room::{CODE_ALPHABET, CODE_LEN};

/// Dove scaricare l'app se non è installata.
pub const DOWNLOAD_URL: &str = "https://github.com/GoldenRose01/FilmParty/releases/latest";

/// True se `code` ha la forma di un codice di stanza (lunghezza e alfabeto).
pub fn is_valid_code(code: &str) -> bool {
    code.len() == CODE_LEN && code.bytes().all(|b| CODE_ALPHABET.contains(&b))
}

/// Pagina HTML per il codice, oppure `None` se il codice non è valido.
/// Il codice è già limitato all'alfabeto, quindi può essere inserito senza escape.
pub fn render(code: &str) -> Option<String> {
    if !is_valid_code(code) {
        return None;
    }
    Some(format!(
        r#"<!doctype html>
<html lang="it">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Unisciti a FilmParty</title>
<style>
body {{ font: 16px system-ui, sans-serif; background: #1b1b1f; color: #e8e8ea; display: flex; min-height: 100vh; align-items: center; justify-content: center; margin: 0; }}
main {{ max-width: 440px; padding: 24px; text-align: center; }}
code {{ font-size: 22px; letter-spacing: 2px; }}
a.button {{ display: inline-block; margin-top: 16px; padding: 10px 16px; background: #1f6feb; color: #fff; border-radius: 6px; text-decoration: none; }}
.muted {{ color: #9a9aa3; font-size: 14px; }}
#fallback {{ display: none; }}
</style>
</head>
<body>
<main>
<h1>Invito a una stanza FilmParty</h1>
<p>Codice: <code>{code}</code></p>
<p class="muted">Apertura di FilmParty in corso…</p>
<div id="fallback">
<p>FilmParty non sembra installato su questo computer.</p>
<a class="button" href="{download}">Scarica FilmParty</a>
<p class="muted">Dopo l'installazione, apri di nuovo questo link.</p>
</div>
</main>
<script>
window.location.href = "filmparty://join/{code}";
setTimeout(function () {{ document.getElementById("fallback").style.display = "block"; }}, 1500);
</script>
</body>
</html>
"#,
        code = code,
        download = DOWNLOAD_URL,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_code_renders_deep_link_and_download() {
        let html = render("ABC234").expect("codice valido");
        assert!(html.contains(r#"window.location.href = "filmparty://join/ABC234""#));
        assert!(html.contains(DOWNLOAD_URL));
        assert!(html.contains("<code>ABC234</code>"));
    }

    #[test]
    fn invalid_codes_are_refused() {
        assert!(render("<script>").is_none());
        assert!(render("abc234").is_none(), "minuscole non ammesse");
        assert!(render("ABC23").is_none(), "troppo corto");
        assert!(render("ABC2345").is_none(), "troppo lungo");
        assert!(render("ABC0O1").is_none(), "caratteri ambigui esclusi");
    }
}
