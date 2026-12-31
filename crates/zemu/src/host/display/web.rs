//! Shows the picture of any machine in a web browser.
//!
//! A small HTTP server delivers one page, and to this page an endless
//! response with one frame after another. The page sends back the keys. It uses
//! only the standard library.

mod browser_keys;
mod frame_format;

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::device::keyboard::KeyEvent;
use crate::device::video::Frame;
use browser_keys::BrowserKeys;
use frame_format::encode_frame;

/// The page that shows the picture.
const PAGE: &str = include_str!("web/page.html");

/// Longest request that is accepted, in bytes.
const REQUEST_SIZE: usize = 16 * 1024;
/// Time in which a request must arrive.
const REQUEST_TIME: Duration = Duration::from_secs(5);
/// Time after which a browser that takes no data is given up.
const SEND_TIME: Duration = Duration::from_secs(10);
/// Time after which an unchanged frame is sent again, to find out whether
/// the browser is still there.
const REPEAT_TIME: Duration = Duration::from_secs(5);

/// Most key events that wait for the machine. More are dropped.
const KEY_EVENT_COUNT: usize = 1000;

/// Names under which the page may be opened.
const LOCAL_NAMES: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// A newest frame waits here until all browsers have fetched it.
#[derive(Default)]
struct NewestFrame {
    frame: Option<Frame>,
    /// The same frame in the form for the browser.
    encoded: Arc<Vec<u8>>,
    /// Increases with every new frame.
    number: u64,
}

/// A key queue holds the keys until the machine takes them.
#[derive(Default)]
struct KeyQueue {
    browser_keys: BrowserKeys,
    events: Vec<KeyEvent>,
}

/// An exchange passes frames from the machine to the connections, and keys
/// in the other direction.
#[derive(Default)]
struct Exchange {
    newest: Mutex<NewestFrame>,
    has_changed: Condvar,
    keys: Mutex<KeyQueue>,
}

impl Exchange {
    /// Get access to the newest frame.
    ///
    /// # Returns
    /// The frame, locked for other threads.
    fn get_newest(&self) -> MutexGuard<'_, NewestFrame> {
        self.newest.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Get access to the keys.
    ///
    /// # Returns
    /// The keys, locked for other threads.
    fn get_keys(&self) -> MutexGuard<'_, KeyQueue> {
        self.keys.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Record what the user does in the browser.
    ///
    /// # Arguments
    /// * `text` - Events, one per line; see `BrowserKeys`.
    fn record_keys(&self, text: &str) {
        let mut keys = self.get_keys();
        for line in text.lines() {
            let events = keys.browser_keys.translate_event(line);
            if keys.events.len() < KEY_EVENT_COUNT {
                keys.events.extend(events);
            }
        }
    }
}

/// A web display serves the picture to browsers on this computer.
///
/// Copies of it belong to the same server, which runs until the program ends.
#[derive(Clone)]
pub struct WebDisplay {
    exchange: Arc<Exchange>,
    address: SocketAddr,
}

impl WebDisplay {
    /// Start the server.
    ///
    /// # Arguments
    /// * `port` - TCP port, or 0 for any free one.
    ///
    /// # Returns
    /// The display.
    ///
    /// # Errors
    /// Fails if the port cannot be used.
    pub fn start(port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let address = listener.local_addr()?;
        let exchange = Arc::new(Exchange::default());
        let server_exchange = Arc::clone(&exchange);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let exchange = Arc::clone(&server_exchange);
                // An error only means that this browser has gone.
                thread::spawn(move || answer_request(stream, &exchange));
            }
        });
        Ok(Self { exchange, address })
    }

    /// Get the address for the browser.
    ///
    /// # Returns
    /// The URL of the page.
    pub fn get_url(&self) -> String {
        format!("http://{}/", self.address)
    }

    /// Show a frame. Returns at once, however slow the browsers are.
    ///
    /// # Arguments
    /// * `frame` - The frame. It is not sent if nothing has changed.
    pub fn show_frame(&self, frame: Frame) {
        let mut newest = self.exchange.get_newest();
        if newest.frame.as_ref() == Some(&frame) {
            return;
        }
        newest.encoded = Arc::new(encode_frame(&frame));
        newest.frame = Some(frame);
        newest.number += 1;
        self.exchange.has_changed.notify_all();
    }

    /// Take the keys pressed and released since the last call.
    ///
    /// # Returns
    /// The events in order.
    pub fn take_key_events(&self) -> Vec<KeyEvent> {
        std::mem::take(&mut self.exchange.get_keys().events)
    }
}

/// Answer one request.
///
/// # Arguments
/// * `stream` - Connection to the browser.
/// * `exchange` - Source of the frames.
///
/// # Errors
/// Fails if the connection is lost.
fn answer_request(
    mut stream: TcpStream,
    exchange: &Exchange,
) -> io::Result<()> {
    stream.set_read_timeout(Some(REQUEST_TIME))?;
    stream.set_write_timeout(Some(SEND_TIME))?;
    stream.set_nodelay(true)?;
    let (head, body) = read_request(&mut stream)?;
    let mut words = head.split_whitespace();
    let (method, path) = (words.next(), words.next());
    if !is_local_request(&head) {
        let text = "Open this page as http://localhost:PORT/\n";
        return send_text(&mut stream, "403 Forbidden", "text/plain", text);
    }
    match (method, path) {
        (Some("GET"), Some("/")) => {
            send_text(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE)
        }
        (Some("GET"), Some("/frames")) => {
            let result = send_frames(&mut stream, exchange);
            // The browser has gone and cannot release its keys any more.
            exchange.record_keys("clear");
            result
        }
        (Some("POST"), Some("/keys")) => {
            exchange.record_keys(&body);
            send_text(&mut stream, "200 OK", "text/plain", "")
        }
        (Some("GET"), _) => {
            let text = "There is only the page /\n";
            send_text(&mut stream, "404 Not Found", "text/plain", text)
        }
        _ => {
            let status = "405 Method Not Allowed";
            send_text(&mut stream, status, "text/plain", "Not possible\n")
        }
    }
}

/// Read a request.
///
/// # Arguments
/// * `stream` - Connection to the browser.
///
/// # Returns
/// The head, which is the request line and all headers, and the body.
///
/// # Errors
/// Fails if the connection is lost or the request is too long.
fn read_request(stream: &mut TcpStream) -> io::Result<(String, String)> {
    let mut request = Vec::new();
    let mut size = None;
    while size.is_none_or(|size| request.len() < size) {
        let mut buffer = [0; 1024];
        let count = stream.read(&mut buffer)?;
        if count == 0 || request.len() + count > REQUEST_SIZE {
            return Err(io::ErrorKind::InvalidData.into());
        }
        request.extend_from_slice(&buffer[..count]);
        if size.is_none() {
            size = find_request_size(&request);
        }
    }
    let request = String::from_utf8_lossy(&request);
    let (head, body) = request.split_once("\r\n\r\n").unwrap_or_default();
    Ok((head.to_string(), body.to_string()))
}

/// Find out how long a request is.
///
/// # Arguments
/// * `request` - What has arrived so far.
///
/// # Returns
/// The size with the body, or nothing if the head is not complete yet.
fn find_request_size(request: &[u8]) -> Option<usize> {
    let end = request.windows(4).position(|bytes| bytes == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&request[..end]);
    let body_size = find_header(&head, "content-length")
        .and_then(|text| text.parse::<usize>().ok())
        .unwrap_or(0);
    Some((end + 4).saturating_add(body_size))
}

/// Find a header.
///
/// # Arguments
/// * `head` - Head of the request.
/// * `name` - Name of the header in lower case.
///
/// # Returns
/// Its value, or nothing if it is missing.
fn find_header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (known, value) = line.split_once(':')?;
        known.eq_ignore_ascii_case(name).then_some(value.trim())
    })
}

/// Check that a request comes from our own page.
///
/// # Arguments
/// * `head` - Head of the request.
///
/// # Returns
/// True if the page has a local name and the request is not from another one.
///
/// # Details
/// A foreign web site can direct its own name to this computer, and it can
/// send requests to local names. It must not read the picture or press keys.
fn is_local_request(head: &str) -> bool {
    let Some(host) = find_header(head, "host") else {
        return false;
    };
    let is_local = LOCAL_NAMES.iter().any(|name| {
        host.strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
    });
    let is_own_page = find_header(head, "origin").is_none_or(|origin| {
        origin
            .split_once("://")
            .is_some_and(|(_, name)| name == host)
    });
    is_local && is_own_page
}

/// Send a complete text.
///
/// # Arguments
/// * `stream` - Connection to the browser.
/// * `status` - Status code and its meaning.
/// * `content_type` - Type of the text.
/// * `text` - The text.
///
/// # Errors
/// Fails if the connection is lost.
fn send_text(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    text: &str,
) -> io::Result<()> {
    let size = text.len();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\n\
         Content-Length: {size}\r\nCache-Control: no-store\r\n\
         Connection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(text.as_bytes())
}

/// Send frames until the browser leaves.
///
/// # Arguments
/// * `stream` - Connection to the browser.
/// * `exchange` - Source of the frames.
///
/// # Errors
/// Always ends with an error, when the connection is lost.
///
/// # Details
/// Frames that arrive while another one is being sent are left out, except
/// the newest.
fn send_frames(stream: &mut TcpStream, exchange: &Exchange) -> io::Result<()> {
    let head = "HTTP/1.1 200 OK\r\n\
                Content-Type: application/octet-stream\r\n\
                Cache-Control: no-store\r\nConnection: close\r\n\r\n";
    stream.write_all(head.as_bytes())?;
    let mut last_number = 0;
    loop {
        let (newest, _) = exchange
            .has_changed
            .wait_timeout_while(exchange.get_newest(), REPEAT_TIME, |newest| {
                newest.number == last_number
            })
            .unwrap_or_else(PoisonError::into_inner);
        last_number = newest.number;
        let encoded = Arc::clone(&newest.encoded);
        drop(newest);
        stream.write_all(&encoded)?;
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/host/display/test_web.rs"]
mod tests;
