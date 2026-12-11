use std::net::SocketAddr;

/// Indirizzo di ascolto: `PORT` (piattaforme di hosting, tutte le interfacce),
/// altrimenti `FILMPARTY_ADDR`, altrimenti locale sulla porta 8080.
fn listen_addr() -> SocketAddr {
    if let Ok(port) = std::env::var("PORT") {
        let port: u16 = port.parse().expect("PORT non valida");
        return SocketAddr::from(([0, 0, 0, 0], port));
    }
    std::env::var("FILMPARTY_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()
        .expect("FILMPARTY_ADDR non valido")
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let addr = listen_addr();
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("FilmParty in ascolto su ws://{addr}/ws");
    axum::serve(listener, filmparty::server::router()).await
}
