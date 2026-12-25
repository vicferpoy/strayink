//! The flows that must keep working, tested with simulated tablets against the real server.

use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::runtime::Runtime;
use tokio::sync::watch;
use tungstenite::{Error, Message, WebSocket};
use xcap::image::{Rgba, RgbaImage};

use crate::ink::{Ink, Layers};
use crate::screen::{Picture, Screen};
use crate::server::{self, Canvas, Session};

const TOKEN: &str = "current";
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// How long to wait before concluding that the server sends nothing.
const SILENCE: Duration = Duration::from_millis(100);

struct Computer {
    address: SocketAddr,
    canvas: Canvas,
    pictures: watch::Sender<Option<Arc<Picture>>>,
    _runtime: Runtime,
}

impl Computer {
    fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let canvas = Canvas::new(Ink::new(Layers::default()));
        canvas.share([100.0, 100.0]);
        let (pictures, shown) = watch::channel(None);
        let session = Session {
            token: TOKEN.into(),
            canvas: canvas.clone(),
            screen: Screen::showing(shown),
            tablets: watch::Sender::new(0),
        };
        let runtime = Runtime::new().unwrap();
        runtime.spawn(server::serve(listener, session));
        Self { address, canvas, pictures, _runtime: runtime }
    }

    fn connect(&self, path: &str, token: &str) -> Tablet {
        let stream = TcpStream::connect(self.address).unwrap();
        stream.set_read_timeout(Some(REPLY_TIMEOUT)).unwrap();
        let (socket, _) = tungstenite::client(format!("ws://{}/{path}", self.address), stream).unwrap();
        let mut tablet = Tablet(socket);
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
        self.pictures.send_replace(Some(Arc::new(image.into())));
    }
}

struct Tablet(WebSocket<TcpStream>);

impl Tablet {
    fn send(&mut self, message: Value) {
        self.0.send(Message::text(message.to_string())).unwrap();
    }

    fn receive(&mut self) -> Value {
        serde_json::from_str(self.0.read().unwrap().to_text().unwrap()).unwrap()
    }

    /// Receives a change of the screen: its width and height, and the change's left and top.
    fn receive_change(&mut self) -> [u16; 4] {
        let message = self.0.read().unwrap().into_data();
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

    // Hovering stays on the computer, so the viewer's next message is the stroke.
    author.send(json!({ "type": "hover", "at": [0.5, 0.5] }));
    let pen = json!([[0.25, 0.25, 0.5], [0.5, 0.5, 1.0], [0.75, 0.5, 0.5]]);
    for (tool, points) in [("pen", &pen), ("rectangle", &pen)] {
        for message in [
            json!({ "type": "begin", "tool": tool, "color": 255 }),
            json!({ "type": "points", "points": points }),
            json!({ "type": "end" }),
        ] {
            author.send(message.clone());
            assert_eq!(viewer.receive(), message);
        }
    }

    let pen = json!({ "tool": "pen", "color": 255, "points": pen });
    let corners = json!([[0.25, 0.25, 0.5], [0.75, 0.5, 0.5]]);
    let rectangle = json!({ "tool": "rectangle", "color": 255, "points": corners });
    let (late, strokes) = computer.join();
    assert_eq!(strokes, json!([pen, rectangle]));
    drop(late);

    // Tablets joining or leaving end the stroke in progress on every other one.
    let next_change = |tablet: &mut Tablet| loop {
        let message = tablet.receive();
        if message["type"] != "end" {
            return message;
        }
    };
    author.send(json!({ "type": "undo" }));
    assert_eq!(next_change(&mut viewer), json!({ "type": "undo" }));
    drop(viewer);
    let (mut viewer, strokes) = computer.join();
    assert_eq!(strokes, json!([pen]));

    // Clearing also drops the stroke in progress, even if more of it arrives later.
    let points = json!({ "type": "points", "points": [[0.5, 0.5, 0.5]] });
    for message in [json!({ "type": "begin", "tool": "pen", "color": 0 }), points.clone()] {
        author.send(message.clone());
        assert_eq!(viewer.receive(), message);
    }
    computer.canvas.clear();
    // The author already shows its own changes, so the first one it gets is the computer's.
    assert_eq!(next_change(&mut author), json!({ "type": "clear" }));
    assert_eq!(next_change(&mut viewer), json!({ "type": "clear" }));
    author.send(points.clone());
    assert_eq!(viewer.receive(), points);
    assert_eq!(computer.join().1, json!([]));

    // Hiding the drawing on the computer is shared too, with tablets that join later as well.
    let hide = json!({ "type": "visibility", "visible": false });
    author.send(hide.clone());
    assert_eq!(next_change(&mut viewer), hide);
    assert_eq!(computer.connect("ink", TOKEN).receive()["visible"], false);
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
    tablet.send(json!("shown"));
    assert_eq!(tablet.receive_change(), [100, 60, 24, 16]);
    tablet.send(json!("shown"));

    computer.show(changed);
    tablet.assert_silence();

    computer.show(RgbaImage::new(60, 100));
    assert_eq!(tablet.receive_change(), [60, 100, 0, 0]);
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
    computer.canvas.resize([200.0, 100.0]);
    assert_eq!(viewer.receive(), json!({ "type": "screen", "screen": [200.0, 100.0] }));
    computer.canvas.share([300.0, 100.0]);
    assert_eq!(viewer.receive(), json!({ "type": "clear" }));
    assert_eq!(viewer.receive(), json!({ "type": "screen", "screen": [300.0, 100.0] }));
    assert_eq!(computer.connect("ink", TOKEN).receive()["screen"], json!([300.0, 100.0]));

    // Sharing stops: tablets are told, those that connect later too.
    let (mut viewer, _) = computer.join();
    computer.canvas.unshare();
    assert_eq!(viewer.receive(), json!({ "type": "screen", "screen": null }));
    assert_eq!(computer.connect("ink", TOKEN).receive()["screen"], json!(null));
}
