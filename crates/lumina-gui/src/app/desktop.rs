//! The parts of the desktop that a window alone cannot do: keeping one
//! client at a time, taking the links the machine hands over, and holding
//! the control of the background service.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

/// The port the running client listens on. A second launch hands its
/// message over to the client that holds the port, instead of opening a
/// second window.
const HANDOVER_PORT: u16 = 17421;

/// What another launch tells the client that is already running.
#[derive(Debug, Clone)]
pub enum Handover {
    /// Bring the window forward.
    Show,
    /// A link the machine handed to the client.
    Link(String),
}

/// The client that is already running.
///
/// The port is the proof: whoever holds it is the client of this machine.
pub struct SingleInstance {
    listener: TcpListener,
}

impl SingleInstance {
    /// Takes the port. None means another client already holds it.
    pub fn take() -> Option<Self> {
        TcpListener::bind(("127.0.0.1", HANDOVER_PORT))
            .ok()
            .map(|listener| Self { listener })
    }

    /// Hands a message over to the client that is already running.
    pub fn handover(message: &str) -> bool {
        let Ok(mut stream) = TcpStream::connect(("127.0.0.1", HANDOVER_PORT)) else {
            return false;
        };
        let _ = stream.write_all(message.as_bytes());
        let _ = stream.write_all(b"\n");
        let _ = stream.flush();
        true
    }

    /// Waits for the messages of other launches.
    pub fn listen(self, on_message: impl Fn(Handover) + Send + 'static) {
        std::thread::spawn(move || {
            for stream in self.listener.incoming() {
                let Ok(stream) = stream else {
                    continue;
                };
                let mut line = String::new();
                if BufReader::new(stream).read_line(&mut line).is_err() {
                    continue;
                }
                let message = line.trim();
                if message == "show" {
                    on_message(Handover::Show);
                } else if let Some(link) = message.strip_prefix("link:") {
                    on_message(Handover::Link(link.to_string()));
                }
            }
        });
    }
}

/// The link the machine handed to the client.
///
/// Lumina takes its own links, and the links of sing-box, so a server
/// that is given as a link can be added without leaving the machine.
pub fn link_from_args(args: &[String]) -> Option<String> {
    args.iter()
        .find(|arg| arg.starts_with("lumina://") || arg.starts_with("sing-box://"))
        .cloned()
}

/// Whether the client was started to stay out of the way.
pub fn starts_hidden(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--minimized")
}
