//! The server: on the loopback address, to requests that name it as their host, come from
//! no other origin, and carry the token.

use std::io::{Cursor, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tiny_http::{Header, Method, Request, Response, Server};

use super::board::Board;
use crate::Failure;

/// The headers every response carries.
const GUARDS: [(&str, &str); 3] = [
    ("Cache-Control", "no-store"),
    ("Referrer-Policy", "no-referrer"),
    ("X-Content-Type-Options", "nosniff"),
];

/// The page, until the page that redraws is served.
const PAGE: &str = "the live city\n";

/// What a request must match: the port in its host and origin, and the token.
pub(crate) struct Guard {
    pub port: u16,
    pub token: String,
}

/// Listens on the loopback address, on `port` or a free one: the server and its port.
pub(crate) fn bind(port: Option<u16>) -> Result<(Arc<Server>, u16), Failure> {
    let asked = port.unwrap_or(0);
    let server = Server::http(("127.0.0.1", asked))
        .map_err(|e| Failure::error(format!("cannot listen on 127.0.0.1:{asked}: {e}")))?;
    let port = server
        .server_addr()
        .to_ip()
        .map(|addr| addr.port())
        .expect("a server bound to an address of IP");
    Ok((Arc::new(server), port))
}

/// Answers requests until `stopped` is set and the server is unblocked. Each stream of
/// events is served on a thread of its own.
pub(crate) fn serve(server: &Server, guard: &Guard, board: &Arc<Board>, stopped: &AtomicBool) {
    loop {
        match server.recv() {
            Ok(request) => answer(request, guard, board),
            Err(_) if stopped.load(Ordering::SeqCst) => return,
            // A connection that could not be accepted: the next one may be.
            Err(_) => {}
        }
    }
}

/// A response with the guards, this status, and this body of this type.
fn reply(status: u16, content_type: Option<&str>, body: Vec<u8>) -> Response<Cursor<Vec<u8>>> {
    let mut response = Response::from_data(body).with_status_code(status);
    let typed = content_type.map(|t| ("Content-Type", t));
    for (name, value) in GUARDS.into_iter().chain(typed) {
        response.add_header(header(name, value));
    }
    response
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("a header of plain ASCII")
}

/// The values of the request's headers named `name`.
fn values<'a>(request: &'a Request, name: &'static str) -> Vec<&'a str> {
    request
        .headers()
        .iter()
        .filter(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
        .collect()
}

/// Whether `a` and `b` are the same, in a time that does not depend on where they differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// The status a request is refused with, checked in this order: a host that is not this
/// address, another origin, a method that is not `GET`, a token missing or wrong.
fn refused(request: &Request, guard: &Guard) -> Option<u16> {
    let host = format!("127.0.0.1:{}", guard.port);
    let origin = format!("http://127.0.0.1:{}", guard.port);
    if values(request, "Host") != [host.as_str()] {
        return Some(403);
    }
    if values(request, "Origin").iter().any(|o| *o != origin) {
        return Some(403);
    }
    if *request.method() != Method::Get {
        return Some(405);
    }
    let token = request
        .url()
        .split_once('?')
        .and_then(|(_, query)| query.split('&').find_map(|pair| pair.strip_prefix("t=")));
    if !token.is_some_and(|t| same(t, &guard.token)) {
        return Some(403);
    }
    None
}

/// Answers one request; a stream of events is handed to a thread of its own.
fn answer(request: Request, guard: &Guard, board: &Arc<Board>) {
    let response = match refused(&request, guard) {
        Some(status) => reply(status, None, Vec::new()),
        None => match request.url().split('?').next().unwrap_or_default() {
            "/" => reply(200, Some("text/html; charset=utf-8"), PAGE.into()),
            "/answer" => match board.answer() {
                Some((number, bytes)) => reply(200, Some("application/json"), bytes.to_vec())
                    .with_header(header("Leyline-Answer", &number.to_string())),
                None => reply(404, None, Vec::new()),
            },
            "/state" => {
                let (_, message) = board.message();
                reply(200, Some("application/json"), format!("{message}\n").into())
            }
            "/events" => {
                let board = Arc::clone(board);
                std::thread::spawn(move || stream(request, &board));
                return;
            }
            _ => reply(404, None, Vec::new()),
        },
    };
    // A client gone before its response is no matter.
    let _ = request.respond(response);
}

/// The stream of events: the message at once, and again each time it changes, each
/// flushed. It ends when writing to it fails.
fn stream(request: Request, board: &Board) {
    let mut writer = request.into_writer();
    let mut head = String::from("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n");
    for (name, value) in GUARDS {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("Connection: close\r\n\r\n");
    if writer
        .write_all(head.as_bytes())
        .and_then(|()| writer.flush())
        .is_err()
    {
        return;
    }
    let (mut seen, mut message) = board.message();
    loop {
        if write!(writer, "data: {message}\n\n")
            .and_then(|()| writer.flush())
            .is_err()
        {
            return;
        }
        (seen, message) = board.next(seen);
    }
}

#[cfg(test)]
mod tests {
    use super::bind;

    #[test]
    fn the_listener_is_on_a_loopback_address() {
        let (server, port) = bind(None).unwrap_or_else(|f| panic!("{}", f.message));
        let addr = server.server_addr().to_ip().unwrap();
        assert!(addr.ip().is_loopback(), "{addr}");
        assert_eq!(addr.port(), port);
        assert_ne!(port, 0);
    }
}
