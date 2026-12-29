//! Serves the tablet page, shares the drawing with every tablet and streams the screen.

use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, TcpListener, UdpSocket};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::routing::get;
use rune::ClipboardImage;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, oneshot, watch};

use crate::ink::{Command, Ink, Step, Stroke};
use crate::screen::{self, EncodeScratch, Picture, Screen};
use crate::snapshots::Snapshots;
use crate::tablet;

pub const PORT: u16 = 7420;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// Tablets ping several times per second, so a silent one is gone.
const TABLET_TIMEOUT: Duration = Duration::from_secs(5);
/// Tell the tablet if the window never answers a clipboard request.
const COPY_TIMEOUT: Duration = Duration::from_secs(5);
/// Maximum pending clipboard replies per tablet.
const COPY_LIMIT: usize = 2;
/// How long a tablet has to answer that the app is quitting.
const GOODBYE: Duration = Duration::from_millis(500);
const CHANGE_BACKLOG: usize = 1024;
/// Close code telling the tablet that its pairing code is no longer valid.
const INVALID_TOKEN: u16 = 4401;
/// Close code telling the tablet that the app is quitting, so there is nothing to wait for.
const APP_CLOSED: u16 = 4001;
/// A binary message on `/ink` is an action byte, a little-endian share ID and a PNG.
const COPY: u8 = 0;
const SNAPSHOT: u8 = 1;
/// The tablet has already put the drawing on its frozen picture.
const FROZEN: u8 = 2;

/// One thread drives the sockets and timers even while Rune or a simulated tablet is blocking.
pub struct Background {
    pub handle: tokio::runtime::Handle,
    stop: oneshot::Sender<()>,
    thread: std::thread::JoinHandle<()>,
}

impl Background {
    pub fn start() -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread().max_blocking_threads(4).enable_all().build()?;
        let handle = runtime.handle().clone();
        let (stop, stopped) = oneshot::channel();
        let thread = std::thread::Builder::new().name("server".into()).spawn(move || {
            // Dropping the sender also stops the server, including at the end of a test.
            runtime.block_on(stopped).ok();
            runtime.shutdown_background();
        })?;
        Ok(Self { handle, stop, thread })
    }

    pub fn shutdown(self) {
        self.stop.send(()).ok();
        self.thread.join().ok();
    }
}

/// The drawing every tablet and the control window share. The computer owns it.
#[derive(Clone)]
pub struct Canvas {
    ink: Arc<Mutex<Ink>>,
    changes: broadcast::Sender<Change>,
    /// Whether the computer shows the drawing, for the control window to follow.
    visible: watch::Sender<bool>,
    /// Whether anything is drawn, for the control window to follow.
    inked: watch::Sender<bool>,
    /// Whose hover still applies. Another tablet or a change of screen can replace it.
    hover_by: Arc<AtomicU64>,
    /// Whether the last tablet left without a word and none has come back.
    lost: watch::Sender<bool>,
    /// Whether recording the screen keeps failing.
    stalled: watch::Sender<bool>,
    /// Set when the app quits.
    quitting: watch::Sender<bool>,
}

#[derive(Clone)]
struct Change {
    origin: Option<u64>,
    /// A rejected gesture goes back only to its author, in the same order as accepted ones.
    command: Option<Command>,
}

#[derive(Serialize)]
struct PenChange<'a> {
    pen: u64,
    #[serde(flatten)]
    command: &'a Command,
}

impl Change {
    async fn relay(self, socket: &mut WebSocket, tablet: u64) -> bool {
        let mine = self.origin == Some(tablet);
        match self.command {
            None => !mine || send(socket, &Reply::Ack { accepted: false }).await,
            Some(command @ (Command::Begin { .. } | Command::Points { .. } | Command::End | Command::Cancel)) => {
                if mine {
                    return !matches!(command, Command::End) || send(socket, &Reply::Ack { accepted: true }).await;
                }
                let pen = self.origin.expect("only a tablet draws a stroke");
                send(socket, &PenChange { pen, command: &command }).await
            }
            // Edits already have a ticket. Visibility always follows the latest value on the host.
            Some(command @ (Command::Edit { .. } | Command::Visibility { .. })) => send(socket, &command).await,
            Some(_) if mine => send(socket, &Reply::Ack { accepted: true }).await,
            Some(command) => send(socket, &command).await,
        }
    }
}

impl Canvas {
    pub fn new(ink: Ink) -> Self {
        let visible = watch::Sender::new(ink.visible());
        let inked = watch::Sender::new(false);
        let changes = broadcast::Sender::new(CHANGE_BACKLOG);
        let (lost, stalled, quitting) = Default::default();
        let ink = Arc::new(Mutex::new(ink));
        let hover_by = Arc::new(AtomicU64::new(u64::MAX));
        Self { ink, changes, visible, inked, hover_by, lost, stalled, quitting }
    }

    pub fn lost(&self) -> watch::Receiver<bool> {
        self.lost.subscribe()
    }

    /// The recorder writes it, and everyone who says so follows it.
    pub fn stalled(&self) -> &watch::Sender<bool> {
        &self.stalled
    }

    /// Tells the tablets that the app is quitting.
    pub fn quit(&self) {
        self.quitting.send_replace(true);
    }

    /// Clears the lost-connection notice once the person acts to pair again.
    pub fn clear_lost(&self) {
        self.set_lost(false);
    }

    fn set_lost(&self, lost: bool) {
        self.lost.send_if_modified(|was| std::mem::replace(was, lost) != lost);
    }

    pub fn visibility(&self) -> watch::Receiver<bool> {
        self.visible.subscribe()
    }

    pub fn inked(&self) -> watch::Receiver<bool> {
        self.inked.subscribe()
    }

    /// Shows or hides the drawing on this computer.
    pub fn set_visible(&self, visible: bool) {
        self.record(&mut self.lock(), None, Command::Visibility { visible });
    }

    /// Clears the drawing here and on every tablet.
    pub fn clear(&self) {
        self.record(&mut self.lock(), None, Command::Clear);
    }

    /// Starts over with something else to share, of `screen` points.
    pub fn share(&self, screen: [f32; 2]) -> u32 {
        let mut ink = self.lock();
        let share = ink.share.wrapping_add(1);
        self.record(&mut ink, None, Command::Share { share, screen });
        share
    }

    #[cfg(test)]
    pub fn share_id(&self) -> u32 {
        self.lock().share
    }

    fn sharing(&self, share: u32) -> bool {
        let ink = self.lock();
        ink.share == share && ink.screen().is_some()
    }

    /// Tells the tablets that nothing is shared any more.
    pub fn unshare(&self) {
        self.record(&mut self.lock(), None, Command::Screen { screen: None });
    }

    /// Keeps the drawing while what is shared changes size.
    pub fn resize(&self, screen: [f32; 2]) {
        let mut ink = self.lock();
        if ink.screen() != Some(screen) {
            self.record(&mut ink, None, Command::Screen { screen: Some(screen) });
        }
    }

    fn apply(&self, tablet: u64, share: u32, command: Command) {
        let mut ink = self.lock();
        // The page discards its pending gestures when it hears about a stop or a new share.
        if ink.share != share || ink.screen().is_none() { return }
        if matches!(command, Command::Hover { at: None }) && self.hover_by.load(Ordering::Relaxed) != tablet {
            return;
        }
        if !command.is_valid() || (matches!(command, Command::End) && !ink.drawing(tablet)) {
            if matches!(command, Command::Text { .. } | Command::Edit { .. } | Command::End) {
                self.changes.send(Change { origin: Some(tablet), command: None }).ok();
            }
            return;
        }
        self.record(&mut ink, Some(tablet), command);
    }

    /// Ends the stroke a leaving tablet was drawing. One begun since goes on, such as one the same
    /// device began over a new connection before the old one was given up.
    fn leave(&self, tablet: u64) {
        let mut ink = self.lock();
        if ink.drawing(tablet) {
            self.record(&mut ink, Some(tablet), Command::End);
        }
        if self.hover_by.load(Ordering::Relaxed) == tablet {
            self.record(&mut ink, Some(tablet), Command::Hover { at: None });
        }
    }

    /// Applies a change and relays it. Sending under the lock keeps every tablet's order of
    /// changes the same as the ink's.
    fn record(&self, ink: &mut Ink, origin: Option<u64>, command: Command) {
        ink.apply(origin.unwrap_or(u64::MAX), command.clone());
        // With nothing shared there is nothing a tablet is missing.
        if let Command::Screen { screen: None } = command {
            self.set_lost(false);
        }
        match command {
            Command::Hover { at: Some(_) } if ink.visible() => self.hover_by.store(origin.unwrap(), Ordering::Relaxed),
            Command::Hover { .. } | Command::Screen { .. } | Command::Share { .. } | Command::Visibility { visible: false } => {
                self.hover_by.store(u64::MAX, Ordering::Relaxed);
            }
            _ => {}
        }
        let drawn = !ink.strokes().is_empty();
        self.inked.send_if_modified(|inked| std::mem::replace(inked, drawn) != drawn);
        if let Command::Visibility { visible } = command {
            self.visible.send_replace(visible);
        }
        if !matches!(command, Command::Hover { .. }) {
            self.changes.send(Change { origin, command: Some(command) }).ok();
        }
    }

    /// The drawing as it is now and the changes that follow it.
    fn join(&self, pen: u64, snapshots: u64) -> (Reply, broadcast::Receiver<Change>) {
        let ink = self.lock();
        let strokes = ink.strokes().to_vec();
        let (undo, redo) = ink.history();
        let (undo, redo) = (undo.to_vec(), redo.to_vec());
        let ready = Reply::Ready {
            share: ink.share, pen, screen: ink.screen(), strokes, active: ink.active(),
            undo, redo, visible: ink.visible(), snapshots,
        };
        (ready, self.changes.subscribe())
    }

    fn lock(&self) -> MutexGuard<'_, Ink> {
        self.ink.lock().expect("no code panics while holding the ink")
    }
}

/// The request can outlive the source while the PNG encodes or the window waits to copy it.
pub struct Export {
    canvas: Canvas,
    share: u32,
    #[cfg(target_os = "linux")]
    permit: Option<(crate::linux::Permit, u64)>,
}

impl Export {
    pub fn current(&self) -> bool {
        #[cfg(target_os = "linux")]
        if crate::linux::failed() || self.permit.as_ref().is_some_and(|(p, epoch)| !p.allowed() || p.epoch() != *epoch) {
            return false;
        }
        self.canvas.sharing(self.share)
    }
}

/// The window answers once the system has accepted or refused the image.
pub type CopyImage = Arc<dyn Fn(ClipboardImage, Export, oneshot::Sender<bool>) + Send + Sync>;

#[derive(Clone)]
pub struct Session {
    pub copy: CopyImage,
    pub token: Arc<str>,
    pub canvas: Canvas,
    pub screen: Screen,
    pub snapshots: Snapshots,
    /// How many tablets are connected.
    pub tablets: watch::Sender<usize>,
}

/// A connected tablet. Dropping it finishes whatever the tablet was doing.
struct Tablet<'a> {
    id: u64,
    session: &'a Session,
    /// Whether its connection ended without it saying that it was leaving.
    lost: bool,
}

impl<'a> Tablet<'a> {
    fn new(session: &'a Session, id: u64) -> Self {
        // Changed together with the count, so that one leaving can't undo what one arriving did.
        session.tablets.send_modify(|count| {
            *count += 1;
            session.canvas.set_lost(false);
        });
        Self { id, session, lost: false }
    }
}

impl Drop for Tablet<'_> {
    fn drop(&mut self) {
        self.session.canvas.leave(self.id);
        let canvas = &self.session.canvas;
        let lost = self.lost && canvas.lock().screen().is_some();
        self.session.tablets.send_modify(|count| {
            *count -= 1;
            #[cfg(target_os = "linux")]
            if *count == 0 { self.session.screen.discard_frames() }
            // While another one is connected, only the count changes.
            canvas.set_lost(lost && *count == 0);
        });
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Incoming {
    Draw { share: u32, #[serde(flatten)] command: Command },
    Request(Request),
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Request {
    Hello { token: String, share: Option<u32> },
    Ping { sent: f64 },
    /// The page went to the background, where the system can cut it off at any moment.
    Away,
    /// And came back.
    Back,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Reply {
    /// The drawing and its history, so that a tablet that joins can undo and redo too.
    /// `snapshots` is how many were taken since the app started.
    Ready {
        share: u32,
        pen: u64,
        screen: Option<[f32; 2]>,
        strokes: Vec<Stroke>,
        active: Vec<(u64, Stroke)>,
        undo: Vec<Step>,
        redo: Vec<Step>,
        visible: bool,
        snapshots: u64,
    },
    Ack { accepted: bool },
    Pong { sent: f64 },
    /// Whether recording the screen keeps failing.
    Recording { failing: bool },
    Copied { ok: bool },
    /// `count` is how many snapshots were taken since the app started.
    Snapshot { saved: bool, count: u64 },
    Snapshots { count: u64 },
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
    let router = Router::new()
        .route("/ink", get(|socket, state| upgrade(socket, state, |s, session, _| serve_ink(s, session))))
        .route("/screen", get(|socket, state| upgrade(socket, state, serve_screen)))
        .with_state(session)
        .merge(tablet::routes());
    listener.set_nonblocking(true)?;
    axum::serve(tokio::net::TcpListener::from_std(listener)?, router).await
}

/// Runs `serve` once the tablet proves it scanned the current pairing code.
async fn upgrade<F>(
    socket: WebSocketUpgrade,
    State(session): State<Session>,
    serve: impl FnOnce(WebSocket, Session, Option<u32>) -> F + Send + 'static,
) -> impl IntoResponse
where
    F: Future<Output = ()> + Send,
{
    socket.on_upgrade(async move |mut socket| {
        let first = tokio::time::timeout(HANDSHAKE_TIMEOUT, socket.recv()).await;
        let Ok(Some(Ok(Message::Text(text)))) = first else { return };
        match serde_json::from_str(&text) {
            Ok(Request::Hello { token, share }) if token == *session.token => serve(socket, session, share).await,
            _ => {
                let frame = CloseFrame { code: INVALID_TOKEN, reason: "invalid pairing code".into() };
                socket.send(Message::Close(Some(frame))).await.ok();
            }
        }
    })
}

async fn serve_ink(mut socket: WebSocket, session: Session) {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let mut snapshots = session.snapshots.changes();
    let mut taken = session.snapshots.taken();
    let (ready, mut changes) = session.canvas.join(id, taken);
    if !send(&mut socket, &ready).await {
        return;
    }
    drop(ready);
    let mut tablet = Tablet::new(&session, id);
    let mut last_hover = None;
    let mut stalled = session.canvas.stalled.subscribe();
    if *stalled.borrow() {
        stalled.mark_changed();
    }
    let mut quitting = session.canvas.quitting.subscribe();
    if *quitting.borrow() {
        quitting.mark_changed();
    }
    let mut copying = VecDeque::new();
    // Leaving is a close frame, or whatever ends a page that said it went to the background.
    // Silence, an error and an end without either lose the tablet.
    let (mut closed, mut away) = (false, false);
    loop {
        // Relaying to another tablet, including a blocked write, cannot extend this one's lifetime.
        let receive = async {
            loop {
                let open = tokio::select! {
                    message = socket.recv() => return message,
                    // The tablet disconnects after five seconds without a reply. Keep answering
                    // pings and relaying strokes while the window has the clipboard request.
                    ok = copy_result(&mut copying) => send(&mut socket, &Reply::Copied { ok }).await,
                    change = changes.recv() => match change {
                        Ok(change) => change.relay(&mut socket, tablet.id).await,
                        // A tablet that fell behind reconnects and gets the whole drawing again.
                        Err(_) => {
                            closed = true;
                            false
                        }
                    },
                    Ok(()) = snapshots.changed() => {
                        let count = session.snapshots.taken();
                        count == std::mem::replace(&mut taken, count) || send(&mut socket, &Reply::Snapshots { count }).await
                    }
                    Ok(()) = stalled.changed() => {
                        let failing = *stalled.borrow_and_update();
                        send(&mut socket, &Reply::Recording { failing }).await
                    }
                    Ok(()) = quitting.changed() => {
                        closed = true;
                        let frame = CloseFrame { code: APP_CLOSED, reason: "closed".into() };
                        socket.send(Message::Close(Some(frame))).await.ok();
                        // Read until it answers: a process that ends with pings unread resets the
                        // connection, and the frame can be lost with it.
                        while let Ok(Some(Ok(_))) = tokio::time::timeout(GOODBYE, socket.recv()).await {}
                        false
                    }
                };
                if !open { return None }
            }
        };
        let open = match tokio::time::timeout(TABLET_TIMEOUT, receive).await {
            Ok(Some(Ok(Message::Text(text)))) => match serde_json::from_str(&text) {
                // Only the computer says what is shared.
                Ok(Incoming::Draw { command: Command::Share { .. } | Command::Screen { .. }, .. }) => true,
                Ok(Incoming::Draw { command: Command::Hover { at }, .. }) if last_hover == Some(at)
                    && session.canvas.hover_by.load(Ordering::Relaxed) == tablet.id => true,
                Ok(Incoming::Draw { share, command }) => {
                    last_hover = match command {
                        Command::Hover { at } => Some(at),
                        _ => None,
                    };
                    session.canvas.apply(tablet.id, share, command);
                    true
                }
                Ok(Incoming::Request(request)) => {
                    away = match request {
                        Request::Away => true,
                        Request::Back => false,
                        Request::Hello { .. } | Request::Ping { .. } => away,
                    };
                    answer(&mut socket, request).await
                }
                Err(error) => {
                    eprintln!("ignored a malformed message: {error}");
                    true
                }
            },
            Ok(Some(Ok(Message::Binary(data)))) => {
                // Leave the quit notice unread for the close handshake below while encoding runs.
                let mut stop = quitting.clone();
                tokio::select! {
                    _ = stop.changed() => true,
                    open = receive_drawing(&mut socket, &session, data, &mut copying, &mut taken) => open,
                }
            }
            Ok(Some(Ok(Message::Close(_)))) => {
                closed = true;
                true
            }
            Ok(Some(Ok(_))) => true,
            _ => false,
        };
        if !open {
            tablet.lost = !(closed || away);
            return;
        }
    }
}

async fn answer(socket: &mut WebSocket, request: Request) -> bool {
    match request {
        Request::Hello { .. } | Request::Away | Request::Back => true,
        Request::Ping { sent } => send(socket, &Reply::Pong { sent }).await,
    }
}

type PendingCopy = std::pin::Pin<Box<tokio::time::Timeout<oneshot::Receiver<bool>>>>;

async fn copy_result(copying: &mut VecDeque<PendingCopy>) -> bool {
    let Some(copied) = copying.front_mut() else { return std::future::pending().await };
    let ok = matches!(copied.await, Ok(Ok(true)));
    copying.pop_front();
    ok
}

async fn receive_drawing(
    socket: &mut WebSocket, session: &Session, data: Bytes, copying: &mut VecDeque<PendingCopy>,
    taken: &mut u64,
) -> bool {
    let Some(action @ (COPY | SNAPSHOT)) = data.first().map(|byte| byte & !FROZEN) else {
        eprintln!("ignored a binary message with an unknown action");
        return true;
    };
    if action == COPY && copying.len() >= COPY_LIMIT {
        return send(socket, &Reply::Copied { ok: false }).await;
    }
    let frozen = data[0] & FROZEN != 0;
    let (canvas, screen, snapshots) = (session.canvas.clone(), session.screen.clone(), session.snapshots.clone());
    let keep = move || -> Result<Option<(ClipboardImage, Export)>, Box<dyn std::error::Error>> {
        let share = u32::from_le_bytes(data.get(1..5).ok_or("missing share ID")?.try_into()?);
        let export = Export {
            canvas, share,
            #[cfg(target_os = "linux")]
            permit: screen.export_permit()?,
        };
        if !export.current() { return Err("the share has ended".into()) }
        let kind = screen.kind(share).ok_or("the source changed")?;
        let image = if frozen {
            screen::frozen(&data[5..])?
        } else {
            screen.annotated(share, &data[5..])?
        };
        if !export.current() { return Err("the share has ended".into()) }
        if action == SNAPSHOT {
            snapshots.add(image, kind, || export.current())?;
            return Ok(None);
        }
        // Rune's slower encoder can sometimes fit a large picture under its 32 MiB limit.
        let image = ClipboardImage::from_png(screen::png(&image)?)
            .or_else(|| ClipboardImage::from_rgba(image.width(), image.height(), &image))
            .ok_or("the picture is too large for the clipboard")?;
        Ok(Some((image, export)))
    };
    let keep = move || keep().map_err(|error| eprintln!("could not keep the picture: {error}"));
    let ok = match tokio::task::spawn_blocking(keep).await {
        Ok(Ok(Some((image, export)))) if export.current() => {
            let (done, copied) = oneshot::channel();
            (session.copy)(image, export, done);
            copying.push_back(Box::pin(tokio::time::timeout(COPY_TIMEOUT, copied)));
            return true;
        }
        Ok(Ok(None)) => true,
        _ => false,
    };
    let reply = match action {
        COPY => Reply::Copied { ok },
        _ => {
            *taken = session.snapshots.taken();
            Reply::Snapshot { saved: ok, count: *taken }
        }
    };
    send(socket, &reply).await
}

async fn serve_screen(mut socket: WebSocket, session: Session, share: Option<u32>) {
    let Some(share) = share else { return };
    let mut pictures = session.screen.pictures();
    pictures.mark_changed();
    let mut shown: Option<Arc<Picture>> = None;
    let mut scratch = EncodeScratch::default();
    loop {
        // A tablet can leave while the screen is still. Release its picture and buffers then.
        tokio::select! {
            changed = pictures.changed() => if changed.is_err() { return },
            // A large change can be the last one for a long time.
            _ = tokio::time::sleep(Duration::from_secs(2)), if scratch.is_large() => {
                scratch = EncodeScratch::default();
                continue;
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                _ => continue,
            },
        }
        let Some(picture) = pictures.borrow_and_update().clone() else {
            shown = None;
            scratch = EncodeScratch::default();
            continue;
        };
        if !session.canvas.sharing(share) || !session.screen.allows(&picture, share) {
            shown = None;
            continue;
        }
        if shown.as_ref().is_some_and(|last| !session.screen.allows(last, share)) { shown = None }
        let previous = shown.take();
        let compare = move || {
            let changes = picture.changes_since(previous.as_deref(), &mut scratch);
            (picture, scratch, changes)
        };
        let Ok((picture, buffers, changes)) = tokio::task::spawn_blocking(compare).await else { return };
        scratch = buffers;
        if !session.canvas.sharing(share) || !session.screen.allows(&picture, share) {
            continue;
        }
        shown = Some(picture);
        let Some(changes) = changes else { continue };
        // A missing acknowledgement must not pin the last picture and encoding buffers.
        let deliver = async {
            socket.send(Message::Binary(changes)).await.is_ok()
                && matches!(socket.recv().await, Some(Ok(Message::Text(text))) if text == "shown")
        };
        if !matches!(tokio::time::timeout(TABLET_TIMEOUT, deliver).await, Ok(true)) { return }
    }
}

async fn send(socket: &mut WebSocket, message: &impl Serialize) -> bool {
    let text = serde_json::to_string(message).expect("messages always serialize");
    matches!(tokio::time::timeout(TABLET_TIMEOUT, socket.send(Message::Text(text.into()))).await, Ok(Ok(())))
}
