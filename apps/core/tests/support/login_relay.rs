//! A relay that knows logins and links and nothing else, for the unit tests of the service.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use weavr_protocol::{Kind, TALK, TALK_KEPT, from_relay, stamp_sender};

/// What the relay will say, and what it was told.
#[derive(Default)]
pub struct Said {
    /// To whoever asks whether a login was confirmed.
    pub confirmed: Value,
    pub logout: StatusCode,
    pub asked: usize,
    /// The credentials that logged out.
    pub left: Vec<String>,
    /// Of each link in turn: its credential, and `opens`, `ends` or the kind of what came over it.
    pub links: Vec<(String, String)>,
    /// The credentials that it takes, each with the account and the computer that it is of.
    pub knows: HashMap<String, Value>,
    /// Instead of whose computer it is that asks.
    pub silent: Option<StatusCode>,
    /// What else it was asked, and with which credential. But for whose computer it is that asks,
    /// it answers that it cannot, or that it did if `does_all`.
    pub rest: Vec<(String, String)>,
    pub does_all: bool,
    /// How it says that it cannot.
    pub refuses: Option<StatusCode>,
    pub server: String,
    /// The first word of each link in turn.
    pub hellos: Vec<Value>,
    /// The credentials whose links it ends for good.
    pub ends: Vec<String>,
    /// What it brings every link besides, right after the welcome.
    pub brings: Vec<Value>,
}

fn bearer(headers: &HeaderMap) -> String {
    let bearer = headers.get("authorization").and_then(|v| v.to_str().ok());
    bearer.unwrap_or_default().replace("Bearer ", "")
}

/// The request at the start of `stream`, which stays there to be read.
async fn head(stream: &TcpStream) -> String {
    let mut start = vec![0; 4096];
    loop {
        let n = stream.peek(&mut start).await.unwrap_or_default();
        let head = String::from_utf8_lossy(&start[..n]).into_owned();
        if n == 0 || head.contains("\r\n\r\n") {
            return head;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

/// One link: it brings a message of can that names the credential it is for.
async fn link(stream: TcpStream, credential: String, said: Arc<Mutex<Said>>) {
    let note = |what: &str| {
        let what = (credential.clone(), what.to_owned());
        said.lock().unwrap().links.push(what);
    };
    let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
    let hello = ws.next().await;
    let Some(Ok(Message::Text(hello))) = hello else {
        panic!("{hello:?}");
    };
    note("opens");
    let (ends, brings) = {
        let mut said = said.lock().unwrap();
        said.hellos.push(serde_json::from_str(&hello).unwrap());
        (said.ends.contains(&credential), said.brings.clone())
    };
    if ends {
        let body = json!({"code": "unauthenticated"});
        let end = from_relay(Kind::Error, "msg_e".into(), "x".into(), body);
        let _ = ws
            .send(Message::text(serde_json::to_string(&end).unwrap()))
            .await;
        return note("ends");
    }
    let features = [TALK, TALK_KEPT];
    let welcome = json!({"version": 1, "server_time": "x", "account_id": "acc_1",
        "device_id": "dev_1", "features": features});
    let body = json!({"from": {"login": "can", "device": "pc"}, "text": credential,
        "to_all": true, "to": []});
    let id = format!("msg_{}", credential.replace(' ', "_"));
    let mut talk = from_relay(Kind::Talk, id, "2026-12-26T09:15:00Z".into(), body);
    stamp_sender(&mut talk, "acc_can", "dev_9");
    talk.team_id = Some("team_1".into());
    for e in [
        from_relay(Kind::Welcome, "msg_w".into(), "x".into(), welcome),
        talk,
    ] {
        let text = serde_json::to_string(&e).unwrap();
        ws.send(Message::text(text)).await.unwrap();
    }
    for e in brings {
        ws.send(Message::text(e.to_string())).await.unwrap();
    }
    while let Some(Ok(message)) = ws.next().await {
        if let Message::Text(text) = message {
            let sent: Value = serde_json::from_str(text.as_str()).unwrap();
            note(sent["type"].as_str().unwrap());
        }
    }
    note("ends");
}

/// Its address.
pub async fn relay(said: &Arc<Mutex<Said>>) -> String {
    let (polled, told) = (Arc::clone(said), Arc::clone(said));
    let (known, other) = (Arc::clone(said), Arc::clone(said));
    let start = || async {
        Json(
            json!({"login_id": "l", "user_code": "AB-12", "interval": 0, "expires_in": 600,
            "verification_uri": "https://github.com/login/device"}),
        )
    };
    let poll = move || async move {
        let mut said = polled.lock().unwrap();
        said.asked += 1;
        Json(said.confirmed.clone())
    };
    let logout = move |headers: HeaderMap| async move {
        let mut said = told.lock().unwrap();
        let credential = bearer(&headers);
        if said.logout.is_success() {
            said.knows.remove(&credential);
        }
        said.left.push(credential);
        said.logout
    };
    let me = move |headers: HeaderMap| async move {
        let mut said = known.lock().unwrap();
        let whose = said.knows.get(&bearer(&headers)).cloned();
        said.rest.push((bearer(&headers), "GET /api/me".to_owned()));
        match (said.silent, whose) {
            (Some(code), _) => Err(code),
            (None, Some(whose)) => Ok(Json(whose)),
            (None, None) => Err(StatusCode::UNAUTHORIZED),
        }
    };
    let rest = move |method: Method, uri: Uri, headers: HeaderMap| async move {
        let what = format!("{method} {}", uri.path());
        let mut said = other.lock().unwrap();
        said.rest.push((bearer(&headers), what));
        match said.does_all {
            true => StatusCode::NO_CONTENT,
            false => said.refuses.unwrap_or(StatusCode::SERVICE_UNAVAILABLE),
        }
    };
    let routes = Router::new()
        .route("/api/login/start", post(start))
        .route("/api/login/poll", post(poll))
        .route("/api/logout", post(logout))
        .route("/api/me", get(me))
        .fallback(any(rest));
    let rest = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let behind = rest.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(rest, routes).await });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    said.lock().unwrap().server.clone_from(&address);
    let said = Arc::clone(said);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let said = Arc::clone(&said);
            tokio::spawn(async move {
                let head = head(&stream).await;
                if head.starts_with("GET /link ") {
                    let bearer = head.lines().find_map(|line| line.split_once("Bearer "));
                    return link(stream, bearer.unwrap().1.to_owned(), said).await;
                }
                let mut rest = TcpStream::connect(behind).await.unwrap();
                let _ = tokio::io::copy_bidirectional(&mut stream, &mut rest).await;
            });
        }
    });
    address
}
