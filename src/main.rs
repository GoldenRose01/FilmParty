use std::net::SocketAddr;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let addr: SocketAddr = std::env::var("FILMPARTY_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()
        .expect("FILMPARTY_ADDR non valido");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("FilmParty in ascolto su ws://{addr}/ws");
    axum::serve(listener, filmparty::server::router()).await
}
