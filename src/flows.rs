//! The flows that must keep working, tested with simulated tablets against the real server.

use std::io::{Cursor, ErrorKind};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::watch;
use tungstenite::{Error, Message, WebSocket};
use xcap::image::{ImageFormat, Rgba, RgbaImage};

use crate::ink::Ink;
use crate::paint::Layers;
use crate::screen::{Picture, Screen};
use crate::server::{self, Background, Canvas, Session};
use crate::sharing::{Sharing, Status};
use crate::snapshots::Snapshots;
use crate::source::{Area, Rect};

const TOKEN: &str = "current";
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// How long to wait before concluding that the server sends nothing.
const SILENCE: Duration = Duration::from_millis(100);

struct Computer {
    address: SocketAddr,
    canvas: Canvas,
    pictures: watch::Sender<Option<Arc<Picture>>>,
    snapshots: Snapshots,
    /// How many tablets are on `/ink`.
    tablets: watch::Receiver<usize>,
    clipboard: std::sync::mpsc::Receiver<(rune::ClipboardImage, server::Export, tokio::sync::oneshot::Sender<bool>)>,
    runtime: Background,
}

impl Computer {
    fn start() -> Self {
        Self::with_screen(|_, shown| Screen::showing(shown))
    }

    fn with_screen(build: impl FnOnce(&Canvas, watch::Receiver<Option<Arc<Picture>>>) -> Screen) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let canvas = Canvas::new(Ink::new(Layers::default()));
        canvas.share([100.0, 100.0]);
        let (pictures, shown) = watch::channel(None);
        let snapshots = Snapshots::default();
        let tablets = watch::Sender::new(0);
        let count = tablets.subscribe();
        let (copy, clipboard) = std::sync::mpsc::channel();
        let session = Session {
            token: TOKEN.into(),
            canvas: canvas.clone(),
            screen: build(&canvas, shown),
            snapshots: snapshots.clone(),
            tablets,
            copy: Arc::new(move |image, export, done| {
                copy.send((image, export, done)).ok();
            }),
        };
        let runtime = Background::start().unwrap();
        runtime.handle.spawn(server::serve(listener, session));
        Self { address, canvas, pictures, snapshots, tablets: count, clipboard, runtime }
    }

    /// Waits until this many tablets are connected. The server is done with one that left by then.
    fn await_tablets(&self, expected: usize) {
        let mut tablets = self.tablets.clone();
        let reached = async { tokio::time::timeout(REPLY_TIMEOUT, tablets.wait_for(|&count| count == expected)).await.map(|_| ()) };
        self.runtime.handle.block_on(reached).expect("the tablets that should be connected");
    }

    fn connect(&self, path: &str, token: &str) -> Tablet {
        let stream = TcpStream::connect(self.address).unwrap();
        stream.set_read_timeout(Some(REPLY_TIMEOUT)).unwrap();
        let (socket, _) = tungstenite::client(format!("ws://{}/{path}", self.address), stream).unwrap();
        let mut tablet = Tablet(socket, self.canvas.share_id());
        tablet.send(json!({ "type": "hello", "token": token }));
        tablet
    }

    /// Connects a tablet and returns it with the strokes it starts with.
    fn join(&self) -> (Tablet, Value) {
        let mut tablet = self.connect("ink", TOKEN);
        let mut ready = tablet.receive();
        assert_eq!(ready["type"], "ready");
        (tablet, ready["strokes"].take())
    }

    fn show(&self, image: RgbaImage) {
        self.pictures.send_replace(Some(Arc::new(Picture::from(image).for_share(self.canvas.share_id()))));
    }
}

struct Tablet(WebSocket<TcpStream>, u32);

impl Tablet {
    fn send(&mut self, mut message: Value) {
        message["share"] = json!(self.1);
        self.0.send(Message::text(message.to_string())).unwrap();
    }

    fn shown(&mut self) {
        self.0.send(Message::text("shown")).unwrap();
    }

    fn event(&mut self) -> Value {
        let Message::Text(text) = self.0.read().unwrap() else { panic!("expected a JSON text frame") };
        let message: Value = serde_json::from_str(&text).unwrap();
        if matches!(message["type"].as_str(), Some("ready" | "share")) {
            self.1 = serde_json::from_value(message["share"].clone()).unwrap();
        }
        message
    }

    fn receive(&mut self) -> Value {
        let mut message = self.event();
        if matches!(message["type"].as_str(), Some("begin" | "points" | "end" | "cancel")) {
            assert!(message.as_object_mut().unwrap().remove("pen").unwrap().is_u64());
        }
        message
    }

    fn ack(&mut self, accepted: bool) {
        assert_eq!(self.event(), json!({ "type": "ack", "accepted": accepted }));
    }

    fn export(&mut self, action: u8, drawing: &RgbaImage) {
        let mut message = Cursor::new(vec![action]);
        message.get_mut().extend(self.1.to_le_bytes());
        message.set_position(5);
        drawing.write_to(&mut message, ImageFormat::Png).unwrap();
        self.0.send(Message::binary(message.into_inner())).unwrap();
    }

    /// Receives a change of the screen: its width and height, and the change's left and top.
    fn receive_change(&mut self) -> [u16; 4] {
        let Message::Binary(message) = self.0.read().unwrap() else { panic!("expected a screen update") };
        assert_eq!(message[8..10], [0xff, 0xd8], "a JPEG follows the header");
        std::array::from_fn(|side| u16::from_le_bytes([message[side * 2], message[side * 2 + 1]]))
    }

    fn assert_silence(&mut self) {
        self.0.get_ref().set_read_timeout(Some(SILENCE)).unwrap();
        match self.0.read() {
            Err(Error::Io(error)) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            other => panic!("expected no message, got {other:?}"),
        }
        self.0.get_ref().set_read_timeout(Some(REPLY_TIMEOUT)).unwrap();
    }
}

#[test]
fn pairing() {
    let computer = Computer::start();
    computer.join();
    for path in ["ink", "screen"] {
        match computer.connect(path, "expired").0.read().unwrap() {
            Message::Close(Some(frame)) => assert_eq!(u16::from(frame.code), 4401),
            other => panic!("expected /{path} to reject the token, got {other:?}"),
        }
    }
}

#[test]
fn shared_drawing() {
    let computer = Computer::start();
    let (mut author, strokes) = computer.join();
    assert_eq!(strokes, json!([]));
    let (mut viewer, _) = computer.join();

    let begin = |id: u32, tool: &str| {
        json!({ "type": "begin", "id": id, "tool": tool, "color": 255, "width": 4.0, "opacity": 0.5, "fill": "tint" })
    };
    let stroke = |id: u32, tool: &str, points: &Value| {
        json!({ "id": id, "tool": tool, "color": 255, "width": 4.0, "opacity": 0.5, "fill": "tint", "points": points })
    };
    let draw = |author: &mut Tablet, viewer: &mut Tablet, id, tool: &str, points: &Value| {
        for message in [begin(id, tool), json!({ "type": "points", "points": points }), json!({ "type": "end" })] {
            author.send(message.clone());
            assert_eq!(viewer.receive(), message);
        }
    };
    // Sends a change and waits until the computer has it.
    let change = |from: &mut Tablet, to: &mut Tablet, message: Value| {
        from.send(message.clone());
        assert_eq!(to.receive(), message);
    };

    // Hovering stays on the computer, so the viewer's next message is the stroke.
    author.send(json!({ "type": "hover", "at": [0.5, 0.5] }));
    let path = json!([[0.25, 0.25, 0.5], [0.5, 0.5, 1.0], [0.75, 0.5, 0.5]]);
    draw(&mut author, &mut viewer, 1, "pen", &path);
    draw(&mut author, &mut viewer, 2, "rectangle", &path);

    let pen = stroke(1, "pen", &path);
    let corners = json!([[0.25, 0.25, 0.5], [0.75, 0.5, 0.5]]);
    let rectangle = stroke(2, "rectangle", &corners);
    let both = json!([pen, rectangle]);
    assert_eq!(computer.join().1, both);

    change(&mut author, &mut viewer, json!({ "type": "undo" }));
    // A tablet that joins can redo and undo what happened before it did.
    let mut late = computer.connect("ink", TOKEN);
    let ready = late.receive();
    assert_eq!(ready["strokes"], json!([pen]));
    assert_eq!(ready["undo"], json!([{ "remove": [0] }]));
    assert_eq!(ready["redo"], json!([{ "insert": [[1, rectangle]] }]));
    change(&mut late, &mut viewer, json!({ "type": "redo" }));
    assert_eq!(computer.join().1, both);

    // Erasing is one step, and undoing it puts the stroke back where it was.
    change(&mut author, &mut viewer, json!({ "type": "erase", "ids": [1, 99] }));
    assert_eq!(computer.join().1, json!([rectangle]));
    change(&mut author, &mut viewer, json!({ "type": "undo" }));
    assert_eq!(computer.join().1, both);

    // Clearing also drops the stroke in progress, even if more of it arrives later.
    let points = json!({ "type": "points", "points": [[0.5, 0.5, 0.5]] });
    change(&mut author, &mut viewer, begin(3, "pen"));
    change(&mut author, &mut viewer, points.clone());
    computer.canvas.clear();
    assert_eq!(viewer.receive(), json!({ "type": "clear" }));
    change(&mut author, &mut viewer, points);
    assert_eq!(computer.join().1, json!([]));
    let (mut late, _) = computer.join();
    change(&mut late, &mut viewer, json!({ "type": "undo" }));
    assert_eq!(computer.join().1, both);

    // Number markers count up as each one is finished.
    let tap = json!([[0.5, 0.5, 0.5]]);
    draw(&mut author, &mut viewer, 4, "number", &tap);
    draw(&mut author, &mut viewer, 5, "number", &tap);
    let strokes = computer.join().1;
    assert_eq!([&strokes[2]["number"], &strokes[3]["number"]], [1, 2]);

    // A text is one command, kept like any other stroke, and one over the limits reaches nobody.
    let written = |words: &str| {
        json!({ "type": "text", "id": 6, "color": 255, "size": 28.0, "at": [0.5, 0.5], "text": words })
    };
    author.send(written(&"x".repeat(501)));
    change(&mut author, &mut viewer, written("¿Más espacio\naquí?"));
    let text = json!({ "id": 6, "tool": "text", "color": 255, "width": 28.0, "opacity": 1.0, "fill": "outline",
        "points": [[0.5, 0.5, 0.5]], "text": "¿Más espacio\naquí?" });
    let strokes = computer.join().1;
    assert_eq!((strokes.as_array().unwrap().len(), &strokes[4]), (5, &text));

    // Hiding the drawing on the computer is shared too, with tablets that join later as well.
    change(&mut author, &mut viewer, json!({ "type": "visibility", "visible": false }));
    assert_eq!(computer.connect("ink", TOKEN).receive()["visible"], false);
}

#[test]
fn shared_drawing_tracks_each_pen_through_a_join_and_disconnect() {
    let computer = Computer::start();
    let mut a = computer.connect("ink", TOKEN);
    let pen_a = a.receive()["pen"].as_u64().unwrap();
    let mut b = computer.connect("ink", TOKEN);
    let pen_b = b.receive()["pen"].as_u64().unwrap();
    assert_ne!(pen_a, pen_b);
    let begin = |id| json!({ "type": "begin", "id": id, "tool": "pen",
        "color": id, "width": 4.0, "opacity": 1.0, "fill": "outline" });
    let points = |x: f32, y: f32| json!({ "type": "points", "points": [[x, y, 0.5]] });
    a.send(begin(1));
    a.send(points(0.0, 0.0));
    let first = b.event();
    assert_eq!(first["type"], "begin");
    assert_eq!(first["pen"], pen_a);
    assert_eq!(b.event()["pen"], pen_a);
    b.send(begin(2));
    b.send(points(1.0, 0.0));
    assert_eq!(a.event()["pen"], pen_b);
    assert_eq!(a.event()["pen"], pen_b);

    let mut viewer = computer.connect("ink", TOKEN);
    let ready = viewer.receive();
    assert_eq!(ready["strokes"], json!([]));
    assert_eq!(ready["active"].as_array().unwrap().len(), 2);
    for (pen, x) in [(pen_a, 0.0), (pen_b, 1.0)] {
        let stroke = ready["active"].as_array().unwrap().iter().find(|item| item[0] == pen).unwrap();
        assert_eq!(stroke[1]["points"], points(x, 0.0)["points"]);
    }

    a.send(points(0.0, 1.0));
    assert_eq!(viewer.event()["pen"], pen_a);
    assert_eq!(b.receive(), points(0.0, 1.0));
    drop(a);
    assert_eq!(viewer.event(), json!({ "type": "end", "pen": pen_a }));
    assert_eq!(b.receive(), json!({ "type": "end" }));
    b.send(points(1.0, 1.0));
    b.send(json!({ "type": "end" }));
    assert_eq!(viewer.event()["pen"], pen_b);
    assert_eq!(viewer.event(), json!({ "type": "end", "pen": pen_b }));
    b.ack(true);
    let ready = computer.connect("ink", TOKEN).receive();
    assert_eq!(ready["active"], json!([]));
    assert_eq!(ready["strokes"][0]["points"], json!([[0.0,0.0,0.5], [0.0,1.0,0.5]]));
    assert_eq!(ready["strokes"][1]["points"], json!([[1.0,0.0,0.5], [1.0,1.0,0.5]]));
    assert_eq!(ready["undo"], json!([{ "remove": [0] }, { "remove": [1] }]));

    viewer.send(begin(3));
    viewer.send(points(0.5, 0.5));
    // A clear between pen-down and lift rejects only that pending stroke.
    assert_eq!(b.receive(), begin(3));
    assert_eq!(b.receive(), points(0.5, 0.5));
    computer.canvas.clear();
    viewer.send(json!({ "type": "end" }));
    assert_eq!(viewer.receive(), json!({ "type": "clear" }));
    viewer.ack(false);
    assert_eq!(computer.join().1, json!([]));
}

#[test]
fn shared_drawing_orders_acknowledgements_with_other_tablets() {
    let computer = Computer::start();
    let (mut a, _) = computer.join();
    let (mut b, _) = computer.join();
    let note = |id, text: &str| json!({ "type": "text", "id": id, "text": text,
        "at": [0.5, 0.5], "size": 20.0, "color": 0 });
    a.send(note(1, "First"));
    a.ack(true);
    // The second tablet writes and undoes before reading the other tablet's change.
    b.send(note(2, "Second"));
    b.send(json!({ "type": "undo" }));
    assert_eq!(b.receive(), note(1, "First"));
    b.ack(true);
    b.ack(true);
    assert_eq!(a.receive(), note(2, "Second"));
    assert_eq!(a.receive(), json!({ "type": "undo" }));
    b.send(note(3, &format!("A{}B", "\n".repeat(500))));
    b.ack(false);
    let ready = computer.connect("ink", TOKEN).receive();
    assert_eq!(ready["strokes"].as_array().unwrap().len(), 1);
    assert_eq!(ready["strokes"][0]["text"], "First");
    assert_eq!(ready["undo"], json!([{ "remove": [0] }]));
    assert_eq!(ready["redo"][0]["insert"][0][1]["text"], "Second");
}

#[test]
fn shared_drawing_edits() {
    let computer = Computer::start();
    let (mut author, _) = computer.join();
    let (mut viewer, _) = computer.join();
    let change = |from: &mut Tablet, to: &mut Tablet, message: Value| {
        from.send(message.clone());
        assert_eq!(to.receive(), message);
    };
    let add = |id| json!({ "type": "text", "id": id, "text": "Price?", "at": [0.25, 0.5], "size": 20.0, "color": 255 });
    change(&mut author, &mut viewer, add(1));
    author.ack(true);
    change(&mut author, &mut viewer, add(2));
    author.ack(true);
    let original = computer.join().1;

    let group = json!({ "type": "edit", "ticket": 1, "changes": [[1, {"group": 7}], [2, {"group": 7}]] });
    change(&mut author, &mut viewer, group.clone());
    assert_eq!(author.receive(), group);
    let pose = json!({ "offset": [0.25, -0.25], "scale": 1.0, "angle": 0.5 });
    let note = json!({ "text": "From €90", "width": 32.0, "bold": true, "background": true, "transform": pose });
    let edit = json!({ "type": "edit", "ticket": 2, "changes": [[1, {"note": note}], [2, {"transform": pose}]] });
    let mut invalid = edit.clone();
    invalid["changes"][0][1]["note"]["width"] = json!(0);
    author.send(invalid);
    author.ack(false);
    change(&mut author, &mut viewer, edit.clone());
    assert_eq!(author.receive(), edit);

    // Every member moves in one step. The new tablet can undo it without losing the group.
    let (mut late, edited) = computer.join();
    assert_eq!(edited[0]["text"], "From €90");
    assert_eq!(edited[0]["bold"], true);
    assert_eq!(edited[0]["background"], true);
    assert_eq!(edited[0]["width"], 32.0);
    for index in 0..2 {
        assert_eq!(edited[index]["group"], 7);
        assert_eq!(edited[index]["transform"], pose);
    }
    change(&mut late, &mut viewer, json!({ "type": "undo" }));
    let grouped = computer.join().1;
    assert_eq!(grouped[0]["text"], "Price?");
    assert_eq!(grouped[0]["group"], 7);
    assert!(grouped[1].get("transform").is_none());
    change(&mut late, &mut viewer, json!({ "type": "undo" }));
    assert_eq!(computer.join().1, original);
    for _ in 0..2 {
        change(&mut late, &mut viewer, json!({ "type": "redo" }));
    }
    assert_eq!(computer.join().1, edited);
}

#[test]
fn stop_sharing() {
    let computer = Computer::start();
    let rect = Rect { x: 0, y: 0, width: 100, height: 100 };
    let area = Area { display: 0, origin: (0, 0), rect, scale: 1.0, whole: true };
    let sharing = Sharing::showing(computer.canvas.clone(), area);
    let (mut tablet, _) = computer.join();

    tablet.send(json!({ "type": "text", "id": 1, "text": "old", "color": 0, "size": 20.0, "at": [0.5, 0.5] }));
    tablet.ack(true);
    sharing.stop_if_current(Some(tablet.1 + 1));
    assert!(matches!(*sharing.status().borrow(), Status::Sharing(_)));
    sharing.stop();
    assert_eq!(tablet.receive(), json!({ "type": "screen", "screen": null }));
    // What the recorder follows: with no area it stops, and no picture goes out.
    assert!(matches!(*sharing.status().borrow(), Status::Idle));
    sharing.stop();
    let idle = computer.connect("ink", TOKEN).receive();
    assert_eq!(idle.get("screen"), Some(&Value::Null));
    for key in ["strokes", "active", "undo", "redo"] { assert_eq!(idle[key], json!([])) }
    tablet.assert_silence();
}

#[test]
fn live_screen() {
    let computer = Computer::start();
    let mut tablet = computer.connect("screen", TOKEN);
    let blank = RgbaImage::new(100, 60);
    let mut changed = blank.clone();
    changed.put_pixel(30, 20, Rgba([255; 4]));

    computer.show(blank);
    assert_eq!(tablet.receive_change(), [100, 60, 0, 0]);

    computer.show(changed.clone());
    tablet.assert_silence();
    tablet.shown();
    assert_eq!(tablet.receive_change(), [100, 60, 24, 16]);
    tablet.shown();

    computer.show(changed);
    tablet.assert_silence();

    computer.show(RgbaImage::new(60, 100));
    assert_eq!(tablet.receive_change(), [60, 100, 0, 0]);
}

#[test]
fn live_screen_never_mixes_sources_of_the_same_size() {
    let computer = Computer::start();
    let (mut tablet, _) = computer.join();
    let (mut viewer, _) = computer.join();
    let image = RgbaImage::new(100, 100);
    computer.show(image.clone());
    let mut old = computer.connect("screen", TOKEN);
    assert_eq!(old.receive_change(), [100, 100, 0, 0]);
    old.shown();
    let share = computer.canvas.share([100.0, 100.0]);
    assert_eq!(viewer.receive(), json!({ "type": "share", "share": share, "screen": [100.0, 100.0] }));
    let mut fresh = computer.connect("screen", TOKEN);
    fresh.assert_silence();
    viewer.export(1, &image);
    assert_eq!(viewer.receive(), json!({ "type": "snapshot", "saved": false, "count": 0 }));
    computer.show(image.clone());
    assert_eq!(fresh.receive_change(), [100, 100, 0, 0]);
    old.assert_silence();

    // Packets already in flight over /ink still carry the previous share.
    tablet.send(json!({ "type": "text", "id": 1, "text": "old", "color": 0, "size": 20.0, "at": [0.5, 0.5] }));
    for action in 0..4 { tablet.export(action, &image) }
    let mut refusals = 0;
    let mut switched = false;
    for _ in 0..5 {
        let reply = tablet.receive();
        match reply["type"].as_str() {
            Some("share") => switched = true,
            Some("snapshot") => { assert_eq!(reply["saved"], false); refusals += 1; }
            Some("copied") => { assert_eq!(reply["ok"], false); refusals += 1; }
            _ => panic!("unexpected reply {reply}"),
        }
    }
    assert!(switched);
    assert_eq!(refusals, 4);
    assert_eq!(computer.snapshots.taken(), 0);
    assert!(computer.clipboard.try_recv().is_err());
    assert_eq!(computer.join().1, json!([]));
    tablet.export(1, &image);
    assert_eq!(tablet.receive(), json!({ "type": "snapshot", "saved": true, "count": 1 }));
}

#[test]
fn snapshots() {
    let computer = Computer::start();
    let (mut tablet, _) = computer.join();
    computer.show(RgbaImage::from_pixel(100, 60, Rgba([0, 0, 255, 255])));
    let (mut peer, _) = computer.join();

    let mut drawing = RgbaImage::new(100, 60);
    drawing.put_pixel(30, 20, Rgba([255, 0, 0, 255]));
    tablet.export(1, &drawing);
    let reply = tablet.receive();
    assert_eq!(reply, json!({ "type": "snapshot", "saved": true, "count": 1 }));
    assert_eq!(peer.receive(), json!({ "type": "snapshots", "count": 1 }));
    let kept = computer.snapshots.kept();
    let png = xcap::image::load_from_memory(&kept[0].png).unwrap().into_rgba8();
    assert_eq!((png.dimensions(), kept[0].width, kept[0].height), ((100, 60), 100, 60));
    assert_eq!(png.get_pixel(30, 20), &Rgba([255, 0, 0, 255]));
    assert_eq!(png.get_pixel(0, 0), &Rgba([0, 0, 255, 255]));

    // Copy waits for the system's answer, including a refusal, and adds no snapshot.
    for ok in [true, false] {
        tablet.export(0, &drawing);
        let (image, export, done) = computer.clipboard.recv_timeout(REPLY_TIMEOUT).unwrap();
        assert!(export.current());
        assert_eq!(xcap::image::load_from_memory(image.png()).unwrap().into_rgba8(), png);
        // The tablet must still hear from the computer while the clipboard is busy.
        tablet.send(json!({ "type": "ping", "sent": 1.0 }));
        assert_eq!(tablet.receive(), json!({ "type": "pong", "sent": 1.0 }));
        done.send(ok).unwrap();
        assert_eq!(tablet.receive(), json!({ "type": "copied", "ok": ok }));
    }

    // A tablet that joins knows how many there are.
    assert_eq!(computer.connect("ink", TOKEN).receive()["snapshots"], 1);

    // A drawing painted for another size of screen is refused.
    tablet.export(1, &RgbaImage::new(60, 100));
    let reply = tablet.receive();
    assert_eq!(reply, json!({ "type": "snapshot", "saved": false, "count": 1 }));
    assert_eq!(computer.snapshots.kept().len(), 1);

    // A frozen window already has its drawing and can outlast a resize of the live one.
    let frozen = RgbaImage::from_pixel(60, 100, Rgba([255, 255, 0, 255]));
    tablet.export(3, &frozen);
    assert_eq!(tablet.receive(), json!({ "type": "snapshot", "saved": true, "count": 2 }));
    let kept = computer.snapshots.kept();
    assert_eq!(xcap::image::load_from_memory(&kept[1].png).unwrap().into_rgba8(), frozen);
    tablet.export(2, &frozen);
    let (image, export, done) = computer.clipboard.recv_timeout(REPLY_TIMEOUT).unwrap();
    assert!(export.current());
    assert_eq!(xcap::image::load_from_memory(image.png()).unwrap().into_rgba8(), frozen);
    done.send(true).unwrap();
    assert_eq!(tablet.receive(), json!({ "type": "copied", "ok": true }));

    // Quitting still closes the connection if the window never answers.
    tablet.export(0, &drawing);
    let (_, export, _pending) = computer.clipboard.recv_timeout(REPLY_TIMEOUT).unwrap();
    computer.canvas.unshare();
    assert!(!export.current());
    assert_eq!(tablet.receive(), json!({ "type": "screen", "screen": null }));
    tablet.export(3, &frozen);
    assert_eq!(tablet.receive(), json!({ "type": "snapshot", "saved": false, "count": 2 }));
    computer.canvas.quit();
    match tablet.0.read().unwrap() {
        Message::Close(Some(frame)) => assert_eq!(u16::from(frame.code), 4001),
        other => panic!("expected the app to close the connection, got {other:?}"),
    }
    drop(tablet);
    computer.await_tablets(0);
}

#[test]
fn shared_drawing_outlives_a_tablet_that_leaves() {
    let computer = Computer::start();
    // The connection a device left behind, which the computer drops after the new one is in use.
    let (old, _) = computer.join();
    let (mut new, _) = computer.join();
    let (mut viewer, _) = computer.join();
    computer.await_tablets(3);

    let begin = json!({ "type": "begin", "id": 1, "tool": "pen", "color": 0, "width": 4.0, "opacity": 1.0, "fill": "tint" });
    new.send(begin.clone());
    assert_eq!(viewer.receive(), begin);
    drop(old);
    computer.await_tablets(2);
    let points = json!({ "type": "points", "points": [[0.5, 0.5, 0.5]] });
    new.send(points.clone());
    assert_eq!(viewer.receive(), points);

    // The tablet that was drawing ends its stroke by leaving.
    drop(new);
    assert_eq!(viewer.receive(), json!({ "type": "end" }));
    assert_eq!(computer.join().1[0]["points"], points["points"]);
}

#[test]
fn shared_drawing_follows_what_is_shared() {
    let computer = Computer::start();
    let (mut author, _) = computer.join();
    let (mut viewer, _) = computer.join();

    // Only the computer says what is shared: a tablet can't.
    author.send(json!({ "type": "screen", "screen": [1.0, 1.0] }));
    author.send(json!({ "type": "undo" }));
    assert_eq!(viewer.receive(), json!({ "type": "undo" }));

    // Resizing what is shared keeps the drawing, and choosing something else clears it.
    for message in [
        json!({ "type": "begin", "id": 1, "tool": "pen", "color": 0, "width": 4.0, "opacity": 1.0, "fill": "tint" }),
        json!({ "type": "points", "points": [[0.5, 0.5, 0.5]] }),
        json!({ "type": "end" }),
    ] {
        author.send(message.clone());
        assert_eq!(viewer.receive(), message);
    }
    computer.canvas.resize([200.0, 100.0]);
    assert_eq!(viewer.receive(), json!({ "type": "screen", "screen": [200.0, 100.0] }));
    let resized = computer.connect("ink", TOKEN).receive();
    assert_eq!(resized["strokes"][0]["points"], json!([[0.5, 0.5, 0.5]]));
    assert_eq!(resized["undo"], json!([{ "remove": [0] }]));
    let share = computer.canvas.share([300.0, 100.0]);
    assert_eq!(viewer.receive(), json!({ "type": "share", "share": share, "screen": [300.0, 100.0] }));
    let mut fresh = computer.connect("ink", TOKEN);
    assert_eq!(fresh.receive()["screen"], json!([300.0, 100.0]));
    // Nothing of the old drawing comes back with undo.
    fresh.send(json!({ "type": "undo" }));
    assert_eq!(viewer.receive(), json!({ "type": "undo" }));
    let ready = computer.connect("ink", TOKEN).receive();
    assert_eq!([&ready["strokes"], &ready["undo"], &ready["redo"]], [&json!([]); 3]);

    // Sharing stops: tablets are told, those that connect later too.
    let (mut viewer, _) = computer.join();
    computer.canvas.unshare();
    assert_eq!(viewer.receive(), json!({ "type": "screen", "screen": null }));
    assert_eq!(computer.connect("ink", TOKEN).receive().get("screen"), Some(&Value::Null));
}

#[cfg(target_os = "linux")]
#[test]
fn live_screen_rejects_a_restored_layout_during_monitor_selection() {
    let computer = Computer::start();
    let rect = Rect { x: 0, y: 0, width: 100, height: 100 };
    let area = Area { display: 0, origin: (0, 0), rect, scale: 1.0, whole: true };
    let sharing = Sharing::showing(computer.canvas.clone(), area);
    let (mut tablet, _) = computer.join();
    let display = rune::Display {
        id: None, name: None, position: (0, 0), size: (100, 100), scale: 1.0, primary: true,
    };
    let original = vec![display.clone()];
    sharing.set_displays(original.clone());
    assert_eq!(tablet.receive(), json!({ "type": "screen", "screen": null }));

    let pending = sharing.layout_changes();
    sharing.set_displays(original.clone());
    assert!(!pending.has_changed().unwrap());
    sharing.set_displays(vec![rune::Display { position: (-100, 0), ..display.clone() }]);
    sharing.set_displays(original.clone());
    let permit = crate::linux::Permit::default();
    assert!(pending.has_changed().unwrap());
    let frame = crate::linux::Frame::sample(100, 100, 0, None).unwrap();
    assert!(!sharing.monitor(&permit, &pending, &original, &display, None, &frame));
    assert!(sharing.preview().is_none());
    assert!(!permit.allowed());
    tablet.assert_silence();
}

#[cfg(target_os = "linux")]
#[test]
fn live_screen_rejects_unverified_and_revoked_frames() {
    use crate::linux::{Frame, Permit};

    let computer = Computer::start();
    let mut tablet = computer.connect("screen", TOKEN);
    let permit = Permit::default();
    let show = |color| {
        let frame = Frame::sample(64, 32, color, None).unwrap();
        computer.pictures.send_replace(Some(Arc::new(Picture::captured(frame, permit.clone(), permit.epoch()))));
    };
    show(0);
    tablet.assert_silence();
    let pending = computer.pictures.borrow().clone().unwrap();
    assert!(permit.clean_window());
    assert!(!pending.allowed());
    show(1);
    assert_eq!(tablet.receive_change(), [64, 32, 0, 0]);
    show(2);
    permit.revoke();
    assert!(!permit.clean_window());
    tablet.shown();
    tablet.assert_silence();

    // A replacement session needs a complete image even if the pixels are identical to the
    // last acknowledged one and the socket missed the intermediate empty watch value.
    let replacement = Permit::default();
    assert!(replacement.verified_monitor());
    assert!(!replacement.clean_window());
    let frame = Frame::sample(64, 32, 1, None).unwrap();
    let picture = Arc::new(Picture::captured(frame, replacement.clone(), replacement.epoch()));
    let rect = crate::source::Rect { x: 8, y: 4, width: 48, height: 24 };
    assert!(Frame::sample(64, 32, 1, Some(crate::source::Rect { x: 17, ..rect })).is_none());
    let region = Frame::sample(64, 32, 1, Some(rect)).unwrap();
    let crop = Picture::captured(region, replacement.clone(), replacement.epoch());
    assert_eq!(crop.size(), [48, 24]);
    assert!(crop.authorized_by(&replacement));
    assert!(!crop.authorized_by(&permit));
    computer.pictures.send_replace(Some(picture));
    assert_eq!(tablet.receive_change(), [64, 32, 0, 0]);
    replacement.revoke();
    assert!(!crop.allowed());
}

#[cfg(target_os = "linux")]
#[test]
fn live_screen_pauses_without_forgetting_the_drawing() {
    use crate::linux::{Frame, Permit};

    let mut source = None;
    let permit = Permit::default();
    assert!(permit.clean_window());
    let computer = Computer::with_screen(|canvas, _| {
        let rect = Rect { x: 0, y: 0, width: 100, height: 100 };
        let area = Area { display: 0, origin: (0, 0), rect, scale: 1.0, whole: true };
        let sharing = Sharing::showing(canvas.clone(), area);
        sharing.window(&permit, String::new(), &Frame::sample(100, 100, 0, None).unwrap());
        source = Some(sharing.clone());
        Screen::linux(&sharing)
    });
    let sharing = source.unwrap();
    let picture = || Arc::new(Picture::captured(Frame::sample(100, 100, 0, None).unwrap(), permit.clone(), permit.epoch()));
    let (mut author, _) = computer.join();
    let (mut viewer, _) = computer.join();
    let points = json!({ "type": "points", "points": [[0.5, 0.5, 0.5]] });
    author.send(json!({ "type": "begin", "id": 1, "tool": "pen", "color": 0, "width": 4.0, "opacity": 1.0, "fill": "tint" }));
    author.send(points.clone());
    assert_eq!(viewer.receive()["type"], "begin");
    assert_eq!(viewer.receive(), points);
    let old_epoch = permit.epoch();
    let queued = picture();
    sharing.publish(&permit, queued.clone());
    sharing.stalled(&permit, old_epoch);
    assert_eq!(viewer.receive(), json!({ "type": "recording", "failing": true }));
    drop(author);
    computer.await_tablets(1);
    assert!(queued.allowed());
    drop(viewer);
    computer.await_tablets(0);
    assert!(permit.allowed());
    assert!(!queued.allowed());
    assert!(sharing.pictures().borrow().is_none());
    let (mut rejoined, strokes) = computer.join();
    assert_eq!(strokes[0]["points"], points["points"]);
    sharing.stalled(&permit, old_epoch);
    rejoined.assert_silence();
    let mut stream = computer.connect("screen", TOKEN);
    sharing.publish(&permit, queued);
    let stale = Picture::captured(Frame::sample(100, 100, 1, None).unwrap(), permit.clone(), old_epoch);
    assert!(!stale.allowed());
    sharing.publish(&permit, Arc::new(stale));
    stream.assert_silence();
    sharing.stalled(&permit, permit.epoch());
    assert_eq!(rejoined.receive(), json!({ "type": "recording", "failing": true }));
    sharing.publish(&permit, picture());
    assert_eq!(rejoined.receive(), json!({ "type": "recording", "failing": false }));
    assert_eq!(stream.receive_change(), [100, 100, 0, 0]);
    assert!(sharing.preview().is_some());
    let drawing = RgbaImage::new(100, 100);
    rejoined.export(0, &drawing);
    let (_, export, _pending) = computer.clipboard.recv_timeout(REPLY_TIMEOUT).unwrap();
    assert!(export.current());
    permit.revoke();
    assert!(!export.current());
    rejoined.export(3, &drawing);
    assert_eq!(rejoined.receive(), json!({ "type": "snapshot", "saved": false, "count": 0 }));
    assert!(sharing.preview().is_none());
}
