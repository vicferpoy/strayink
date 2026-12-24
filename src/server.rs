//! Serves the tablet page, shares the drawing with every tablet and streams the screen.

use std::net::{IpAddr, Ipv4Addr, TcpListener, UdpSocket};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::http::header::CONTENT_TYPE;
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, watch};

use crate::ink::{Command, Ink, Stroke};
use crate::screen::{Picture, Screen};

pub const PORT: u16 = 7420;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// Tablets ping several times per second, so a silent one is gone.
const TABLET_TIMEOUT: Duration = Duration::from_secs(5);
const CHANGE_BACKLOG: usize = 1024;
/// Close code telling the tablet that its pairing code is no longer valid.
const INVALID_TOKEN: u16 = 4401;

/// The drawing every tablet and the control window share. The computer owns it.
#[derive(Clone)]
pub struct Canvas {
    ink: Arc<Mutex<Ink>>,
    changes: broadcast::Sender<Change>,
}

#[derive(Clone)]
struct Change {
    /// The tablet that made the change and so already shows it.
    origin: Option<u64>,
    command: Command,
}

impl Canvas {
    pub fn new(ink: Ink) -> Self {
        Self { ink: Arc::new(Mutex::new(ink)), changes: broadcast::Sender::new(CHANGE_BACKLOG) }
    }

    /// Clears the drawing here and on every tablet.
    pub fn clear(&self) {
        self.apply(None, Command::Clear);
    }

    fn apply(&self, origin: Option<u64>, command: Command) {
        // Sending under the lock keeps every tablet's order of changes the same as the ink's.
        let mut ink = self.lock();
        ink.apply(command.clone());
        if !matches!(command, Command::Hover { .. }) {
            self.changes.send(Change { origin, command }).ok();
        }
    }

    /// The drawing as it is now and the changes that follow it.
    fn join(&self) -> (Reply, broadcast::Receiver<Change>) {
        // The drawing is sent as finished strokes, so whatever is being drawn ends here.
        self.apply(None, Command::End);
        let ink = self.lock();
        let ready = Reply::Ready { screen: ink.screen(), strokes: ink.strokes().to_vec() };
        (ready, self.changes.subscribe())
    }

    fn lock(&self) -> MutexGuard<'_, Ink> {
        self.ink.lock().expect("no code panics while holding the ink")
    }
}

#[derive(Clone)]
pub struct Session {
    pub token: Arc<str>,
    pub canvas: Canvas,
    pub screen: Screen,
    /// How many tablets are connected.
    pub tablets: watch::Sender<usize>,
}

/// A connected tablet. Dropping it finishes whatever the tablet was doing.
struct Tablet<'a> {
    id: u64,
    session: &'a Session,
}

impl<'a> Tablet<'a> {
    fn new(session: &'a Session) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        session.tablets.send_modify(|count| *count += 1);
        Self { id: NEXT_ID.fetch_add(1, Ordering::Relaxed), session }
    }

    fn apply(&self, command: Command) {
        self.session.canvas.apply(Some(self.id), command);
    }
}

impl Drop for Tablet<'_> {
    fn drop(&mut self) {
        self.apply(Command::End);
        self.apply(Command::Hover { at: None });
        self.session.tablets.send_modify(|count| *count -= 1);
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Incoming {
    Draw(Command),
    Request(Request),
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Request {
    Hello { token: String },
    Ping { sent: f64 },
    Copy,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Reply {
    Ready { screen: [f32; 2], strokes: Vec<Stroke> },
    Pong { sent: f64 },
    Copied { ok: bool },
}

/// The address other devices on the network reach this computer at.
pub fn lan_address() -> Option<Ipv4Addr> {
    // Connecting a UDP socket sends nothing; it only picks the interface with the default route.
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) => Some(address),
        IpAddr::V6(_) => None,
    }
}

pub async fn serve(listener: TcpListener, session: Session) -> std::io::Result<()> {
    let page = |content_type: &'static str, body: &'static str| {
        get(move || async move { ([(CONTENT_TYPE, content_type)], body) })
    };
    let router = Router::new()
        .route("/", get(|| async { Html(include_str!("../web/index.html")) }))
        .route("/style.css", page("text/css", include_str!("../web/style.css")))
        .route("/app.js", page("text/javascript", include_str!("../web/app.js")))
        .route("/ink", get(|socket, state| upgrade(socket, state, serve_ink)))
        .route("/screen", get(|socket, state| upgrade(socket, state, serve_screen)))
        .with_state(session);
    listener.set_nonblocking(true)?;
    axum::serve(tokio::net::TcpListener::from_std(listener)?, router).await
}

/// Runs `serve` once the tablet proves it scanned the current pairing code.
async fn upgrade<F>(
    socket: WebSocketUpgrade,
    State(session): State<Session>,
    serve: impl FnOnce(WebSocket, Session) -> F + Send + 'static,
) -> impl IntoResponse
where
    F: Future<Output = ()> + Send,
{
    socket.on_upgrade(async move |mut socket| {
        let first = tokio::time::timeout(HANDSHAKE_TIMEOUT, socket.recv()).await;
        let Ok(Some(Ok(Message::Text(text)))) = first else { return };
        match serde_json::from_str(&text) {
            Ok(Request::Hello { token }) if token == *session.token => serve(socket, session).await,
            _ => {
                let frame = CloseFrame { code: INVALID_TOKEN, reason: "invalid pairing code".into() };
                socket.send(Message::Close(Some(frame))).await.ok();
            }
        }
    })
}

async fn serve_ink(mut socket: WebSocket, session: Session) {
    let (ready, mut changes) = session.canvas.join();
    if !send(&mut socket, &ready).await {
        return;
    }
    let tablet = Tablet::new(&session);
    loop {
        let open = tokio::select! {
            message = tokio::time::timeout(TABLET_TIMEOUT, socket.recv()) => match message {
                Ok(Some(Ok(Message::Text(text)))) => match serde_json::from_str(&text) {
                    Ok(Incoming::Draw(command)) => {
                        tablet.apply(command);
                        true
                    }
                    Ok(Incoming::Request(request)) => answer(&mut socket, &session, request).await,
                    Err(error) => {
                        eprintln!("ignored a malformed message: {error}");
                        true
                    }
                },
                Ok(Some(Ok(_))) => true,
                Ok(Some(Err(_)) | None) | Err(_) => false,
            },
            change = changes.recv() => match change {
                Ok(change) if change.origin == Some(tablet.id) => true,
                Ok(change) => send(&mut socket, &change.command).await,
                // A tablet that fell behind reconnects and gets the whole drawing again.
                Err(_) => false,
            },
        };
        if !open {
            return;
        }
    }
}

async fn answer(socket: &mut WebSocket, session: &Session, request: Request) -> bool {
    match request {
        Request::Hello { .. } => true,
        Request::Ping { sent } => send(socket, &Reply::Pong { sent }).await,
        Request::Copy => {
            let screen = session.screen.clone();
            let copy = move || screen.copy().inspect_err(|error| eprintln!("copy failed: {error}")).is_ok();
            let ok = tokio::task::spawn_blocking(copy).await.unwrap_or(false);
            send(socket, &Reply::Copied { ok }).await
        }
    }
}

async fn serve_screen(mut socket: WebSocket, session: Session) {
    let mut pictures = session.screen.pictures();
    pictures.mark_changed();
    let mut shown = None;
    while pictures.changed().await.is_ok() {
        let Some(picture) = pictures.borrow_and_update().clone() else { continue };
        let previous: Option<Arc<Picture>> = shown.replace(picture.clone());
        let compare = move || picture.changes_since(previous.as_deref());
        let Ok(Some(changes)) = tokio::task::spawn_blocking(compare).await else { continue };
        if socket.send(Message::Binary(changes)).await.is_err() {
            return;
        }
        // The tablet answers once it shows them, so a slow network skips pictures, not queues them.
        if !matches!(socket.recv().await, Some(Ok(Message::Text(_)))) {
            return;
        }
    }
}

async fn send(socket: &mut WebSocket, message: &impl Serialize) -> bool {
    let text = serde_json::to_string(message).expect("messages always serialize");
    socket.send(Message::Text(text.into())).await.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::{Layers, Tool};

    fn canvas_with_a_stroke() -> Canvas {
        let canvas = Canvas::new(Ink::new([100.0, 100.0], Layers::default()));
        canvas.apply(Some(1), Command::Begin { tool: Tool::Pen, color: 0 });
        canvas.apply(Some(1), Command::Points { points: vec![[0.5, 0.5, 0.5]] });
        canvas.apply(Some(1), Command::End);
        canvas
    }

    fn stroke_count(canvas: &Canvas) -> usize {
        match canvas.join().0 {
            Reply::Ready { strokes, .. } => strokes.len(),
            _ => unreachable!("joining always answers with the drawing"),
        }
    }

    #[test]
    fn clearing_on_the_computer_reaches_connected_tablets() {
        let canvas = canvas_with_a_stroke();
        let (_, mut changes) = canvas.join();
        canvas.clear();
        let change = changes.try_recv().unwrap();
        assert_eq!((change.origin, change.command), (None, Command::Clear));
    }

    #[test]
    fn a_tablet_that_joins_gets_the_drawing_as_it_is_now() {
        let canvas = canvas_with_a_stroke();
        assert_eq!(stroke_count(&canvas), 1);
        canvas.clear();
        assert_eq!(stroke_count(&canvas), 0);
    }

    #[test]
    fn hovering_is_not_shared() {
        let canvas = canvas_with_a_stroke();
        let (_, mut changes) = canvas.join();
        canvas.apply(Some(1), Command::Hover { at: Some([0.5, 0.5]) });
        assert!(changes.try_recv().is_err());
    }

    #[test]
    fn messages_parse_as_drawing_commands_or_requests() {
        let parse = |text| serde_json::from_str::<Incoming>(text).unwrap();
        let begin = parse(r#"{"type":"begin","tool":"ellipse","color":255}"#);
        assert!(matches!(begin, Incoming::Draw(Command::Begin { tool: Tool::Ellipse, color: 255 })));
        assert!(matches!(parse(r#"{"type":"copy"}"#), Incoming::Request(Request::Copy)));
    }
}
