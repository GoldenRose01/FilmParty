//! Test di integrazione: avvia il server vero e parla con client WebSocket.

use std::net::SocketAddr;
use std::time::Duration;

use filmparty::server::ServerConfig;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

async fn start_server() -> SocketAddr {
    start_server_with(ServerConfig::default()).await
}

async fn start_server_with(config: ServerConfig) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, filmparty::server::router_with(config))
            .await
            .unwrap();
    });
    addr
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(addr: SocketAddr) -> Ws {
    let url = format!("ws://{addr}/ws");
    let (ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    ws
}

async fn send(ws: &mut Ws, value: Value) {
    ws.send(Message::Text(value.to_string().into()))
        .await
        .unwrap();
}

async fn recv(ws: &mut Ws) -> Value {
    loop {
        let frame = ws.next().await.expect("connessione chiusa").unwrap();
        if let Message::Text(text) = frame {
            return serde_json::from_str(text.as_str()).unwrap();
        }
    }
}

#[tokio::test]
async fn four_people_can_join_and_fifth_is_refused() {
    let addr = start_server().await;

    let mut host = connect(addr).await;
    send(&mut host, json!({"type": "create_room", "name": "Ana"})).await;
    let created = recv(&mut host).await;
    assert_eq!(created["type"], "room_created");
    let code = created["code"].as_str().unwrap().to_string();

    let mut guests = Vec::new();
    for name in ["Bruno", "Carla", "Dario"] {
        let mut ws = connect(addr).await;
        send(
            &mut ws,
            json!({"type": "join_room", "code": code, "name": name}),
        )
        .await;
        let joined = recv(&mut ws).await;
        assert_eq!(joined["type"], "joined", "{name} doveva entrare");
        guests.push(ws);
    }

    let mut fifth = connect(addr).await;
    send(
        &mut fifth,
        json!({"type": "join_room", "code": code, "name": "Elena"}),
    )
    .await;
    let refused = recv(&mut fifth).await;
    assert_eq!(refused["type"], "error");
    assert!(refused["message"].as_str().unwrap().contains("piena"));
}

#[tokio::test]
async fn control_is_broadcast_to_the_room_only() {
    let addr = start_server().await;

    let mut host = connect(addr).await;
    send(&mut host, json!({"type": "create_room", "name": "Ana"})).await;
    let code = recv(&mut host).await["code"].as_str().unwrap().to_string();

    let mut guest = connect(addr).await;
    send(
        &mut guest,
        json!({"type": "join_room", "code": code, "name": "Bruno"}),
    )
    .await;
    recv(&mut guest).await;
    // L'host riceve l'avviso dell'ingresso del nuovo membro.
    assert_eq!(recv(&mut host).await["type"], "member_joined");

    send(
        &mut guest,
        json!({"type": "control", "action": "pause", "position_ms": 12_000}),
    )
    .await;
    for ws in [&mut host, &mut guest] {
        let state = recv(ws).await;
        assert_eq!(state["type"], "state");
        assert_eq!(state["playback"]["playing"], false);
        assert_eq!(state["playback"]["position_ms"], 12_000);
    }

    // Un'estranea non riceve nulla dalla stanza.
    let mut outsider = connect(addr).await;
    send(&mut outsider, json!({"type": "ping", "client_time_ms": 7})).await;
    assert_eq!(recv(&mut outsider).await["type"], "pong");
}

#[tokio::test]
async fn ping_returns_client_timestamp_and_server_time() {
    let addr = start_server().await;
    let mut ws = connect(addr).await;
    send(&mut ws, json!({"type": "ping", "client_time_ms": 1234})).await;
    let pong = recv(&mut ws).await;
    assert_eq!(pong["type"], "pong");
    assert_eq!(pong["client_time_ms"], 1234);
    assert!(pong["server_time_ms"].as_u64().unwrap() > 0);
}

#[tokio::test]
async fn leaving_notifies_remaining_members_and_frees_slot() {
    let addr = start_server().await;

    let mut host = connect(addr).await;
    send(&mut host, json!({"type": "create_room", "name": "Ana"})).await;
    let code = recv(&mut host).await["code"].as_str().unwrap().to_string();

    let mut guest = connect(addr).await;
    send(
        &mut guest,
        json!({"type": "join_room", "code": code, "name": "Bruno"}),
    )
    .await;
    let guest_id = recv(&mut guest).await["you"].as_u64().unwrap();
    assert_eq!(recv(&mut host).await["type"], "member_joined");

    send(&mut guest, json!({"type": "leave"})).await;
    let left = recv(&mut host).await;
    assert_eq!(left["type"], "member_left");
    assert_eq!(left["id"], guest_id);

    // Il posto liberato può essere occupato da un nuovo ingresso.
    for name in ["Carla", "Dario", "Elena"] {
        let mut ws = connect(addr).await;
        send(
            &mut ws,
            json!({"type": "join_room", "code": code, "name": name}),
        )
        .await;
        assert_eq!(
            recv(&mut ws).await["type"],
            "joined",
            "{name} doveva entrare"
        );
    }
}

#[tokio::test]
async fn control_commands_are_rate_limited() {
    let addr = start_server_with(ServerConfig {
        control_per_sec: 2,
        ..ServerConfig::default()
    })
    .await;
    let mut ws = connect(addr).await;
    send(&mut ws, json!({"type": "create_room", "name": "Ana"})).await;
    recv(&mut ws).await;

    for pos in 0..3 {
        send(
            &mut ws,
            json!({"type": "control", "action": "seek", "position_ms": pos}),
        )
        .await;
    }
    assert_eq!(recv(&mut ws).await["type"], "state");
    assert_eq!(recv(&mut ws).await["type"], "state");
    let third = recv(&mut ws).await;
    assert_eq!(third["type"], "error");
    assert!(third["message"].as_str().unwrap().contains("rallenta"));
}

#[tokio::test]
async fn silent_connection_is_closed_after_idle_timeout() {
    let addr = start_server_with(ServerConfig {
        idle_timeout: Duration::from_millis(200),
        ..ServerConfig::default()
    })
    .await;
    let mut ws = connect(addr).await;
    let closed = tokio::time::timeout(Duration::from_secs(3), ws.next()).await;
    match closed {
        Ok(None) | Ok(Some(Err(_))) => {}
        Ok(Some(Ok(frame))) => assert!(frame.is_close(), "atteso chiusura, ricevuto {frame:?}"),
        Err(_) => panic!("la connessione inattiva non è stata chiusa"),
    }
}

async fn http_get(addr: SocketAddr, path: &str) -> (u16, String) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).await.unwrap();
    let status: u16 = raw.split_whitespace().nth(1).unwrap().parse().unwrap();
    let body = raw.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (status, body)
}

#[tokio::test]
async fn health_endpoint_is_ok() {
    let addr = start_server().await;
    let (status, body) = http_get(addr, "/health").await;
    assert_eq!(status, 200);
    assert_eq!(body, "ok");
}

#[tokio::test]
async fn invite_link_serves_landing_page_for_valid_code() {
    let addr = start_server().await;
    let (status, body) = http_get(addr, "/r/ABC234").await;
    assert_eq!(status, 200);
    assert!(body.contains("filmparty://join/ABC234"));
}

#[tokio::test]
async fn invite_link_rejects_malformed_code() {
    let addr = start_server().await;
    let (status, body) = http_get(addr, "/r/%3Cscript%3E").await;
    assert_eq!(status, 400);
    assert!(!body.contains("<script>"));
}
