# Changelog

## 0.1.0

Prima release per Windows.

- Browser desktop con barra degli strumenti e pagine di YouTube, Netflix, Prime Video, Disney+, Max e Crunchyroll.
- Stanze da al massimo 4 partecipanti. Play, pausa e posizione sono sincronizzati tra chi guarda con il proprio account.
- Link di invito: il creatore della stanza copia il link, chi lo apre entra nella stanza. Se l'app manca, la pagina del link spiega come scaricarla.
- Installer per utente (senza privilegi di amministratore), con WebView2 scaricato se manca.

Note:
- L'installer non è firmato con un certificato Authenticode: Windows SmartScreen mostra un avviso. Scegli "Ulteriori informazioni" e poi "Esegui comunque".
- L'integrità si verifica con `SHA256SUMS` e la firma `SHA256SUMS.sig` (vedi README).
- Ogni partecipante deve avere un proprio abbonamento ai servizi che guarda. FilmParty non trasmette né ritrasmette video.
