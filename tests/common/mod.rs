//! Helpers shared by the black-box HTTP and WebSocket tests.
#![allow(dead_code)] // each test binary uses its own subset

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request, StatusCode, header};
use serde_json::Value;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tower::ServiceExt;

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| {
            panic!(
                "{e}: {} {}",
                self.status,
                String::from_utf8_lossy(&self.body)
            )
        })
    }
}

pub async fn temp_workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("md2script-{name}-{}", uuid::Uuid::new_v4()));
    tokio::fs::create_dir_all(&dir).await.unwrap();
    dir
}

/// Send one request. `headers` may carry an `authorization` entry.
pub async fn call(
    app: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    json: Option<Value>,
) -> Reply {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    let body = json.map_or_else(Body::empty, |v| Body::from(v.to_string()));
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let (parts, body) = res.into_parts();
    Reply {
        status: parts.status,
        headers: parts.headers,
        body: to_bytes(body, 64 * 1024 * 1024).await.unwrap().to_vec(),
    }
}

pub async fn spawn_server(app: Router) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

/// Perform the WebSocket handshake and return the stream plus the raw response head.
pub async fn ws_handshake(
    addr: SocketAddr,
    path: &str,
    extra_headers: &str,
) -> std::io::Result<(TcpStream, String)> {
    let mut stream = TcpStream::connect(addr).await?;
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{extra_headers}\r\n"
    );
    stream.write_all(req.as_bytes()).await?;
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await?);
    }
    Ok((stream, String::from_utf8_lossy(&head).into_owned()))
}

pub async fn ws_connect(addr: SocketAddr, path: &str) -> std::io::Result<TcpStream> {
    let (stream, head) = ws_handshake(addr, path, "").await?;
    assert!(
        head.starts_with("HTTP/1.1 101"),
        "WS upgrade failed: {head}"
    );
    Ok(stream)
}

pub async fn ws_send_text(stream: &mut TcpStream, payload: &str) {
    let bytes = payload.as_bytes();
    let mut frame = Vec::with_capacity(14 + bytes.len());
    frame.push(0x81); // FIN + Text
    if bytes.len() < 126 {
        frame.push(0x80 | (bytes.len() as u8));
    } else if bytes.len() <= 65535 {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(&[0, 0, 0, 0]); // 4-byte zero mask key (valid RFC 6455)
    frame.extend_from_slice(bytes);
    stream.write_all(&frame).await.unwrap();
}

pub async fn ws_recv_text(stream: &mut TcpStream) -> String {
    loop {
        let mut h2 = [0u8; 2];
        stream.read_exact(&mut h2).await.unwrap();
        let len = match h2[1] & 0x7f {
            126 => stream.read_u16().await.unwrap() as usize,
            127 => stream.read_u64().await.unwrap() as usize,
            short => short as usize,
        };
        // Server frames are never masked (RFC 6455 section 5.1).
        let mut buf = vec![0u8; len];
        stream.read_exact(&mut buf).await.unwrap();
        if h2[0] & 0x0f == 0x1 {
            return String::from_utf8(buf).unwrap();
        }
    }
}

/// Read messages until one has `kind` as its type. Fails after three seconds.
pub async fn ws_wait_for(stream: &mut TcpStream, kind: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let msg: Value = serde_json::from_str(&ws_recv_text(stream).await).unwrap();
            if msg["type"] == kind {
                return msg;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no '{kind}' message arrived"))
}
