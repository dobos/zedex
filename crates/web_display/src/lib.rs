//! Shows the picture of any machine in a web browser.
//!
//! A small HTTP server delivers one page, and to this page an endless
//! response with one frame after another. It uses only the standard library.

mod frame_format;

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use emulator::video::Frame;
use frame_format::encode_frame;

/// The page that shows the picture.
const PAGE: &str = include_str!("page.html");

/// Longest request that is accepted, in bytes.
const REQUEST_SIZE: usize = 16 * 1024;
/// Time in which a request must arrive.
const REQUEST_TIME: Duration = Duration::from_secs(5);
/// Time after which a browser that takes no data is given up.
const SEND_TIME: Duration = Duration::from_secs(10);
/// Time after which an unchanged frame is sent again, to find out whether
/// the browser is still there.
const REPEAT_TIME: Duration = Duration::from_secs(5);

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

/// A frame exchange passes frames from the machine to the connections.
#[derive(Default)]
struct FrameExchange {
    newest: Mutex<NewestFrame>,
    has_changed: Condvar,
}

impl FrameExchange {
    /// Get access to the newest frame.
    ///
    /// # Returns
    /// The frame, locked for other threads.
    fn get_newest(&self) -> MutexGuard<'_, NewestFrame> {
        self.newest.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A web display serves the picture to browsers on this computer.
///
/// Copies of it belong to the same server, which runs until the program ends.
#[derive(Clone)]
pub struct WebDisplay {
    exchange: Arc<FrameExchange>,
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
        let exchange = Arc::new(FrameExchange::default());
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
    exchange: &FrameExchange,
) -> io::Result<()> {
    stream.set_read_timeout(Some(REQUEST_TIME))?;
    stream.set_write_timeout(Some(SEND_TIME))?;
    stream.set_nodelay(true)?;
    let request = read_request(&mut stream)?;
    let mut words = request.split_whitespace();
    let (method, path) = (words.next(), words.next());
    if !is_local_request(&request) {
        let text = "Open this page as http://localhost:PORT/\n";
        return send_text(&mut stream, "403 Forbidden", "text/plain", text);
    }
    match (method, path) {
        (Some("GET"), Some("/")) => {
            send_text(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE)
        }
        (Some("GET"), Some("/frames")) => send_frames(&mut stream, exchange),
        (Some("GET"), _) => {
            let text = "There is only the page /\n";
            send_text(&mut stream, "404 Not Found", "text/plain", text)
        }
        _ => {
            let status = "405 Method Not Allowed";
            send_text(&mut stream, status, "text/plain", "Only GET\n")
        }
    }
}

/// Read the head of a request.
///
/// # Arguments
/// * `stream` - Connection to the browser.
///
/// # Returns
/// The request line and all headers.
///
/// # Errors
/// Fails if the connection is lost or the request is too long.
fn read_request(stream: &mut TcpStream) -> io::Result<String> {
    let mut request = Vec::new();
    let mut buffer = [0; 1024];
    while !request.windows(4).any(|window| window == b"\r\n\r\n") {
        let size = stream.read(&mut buffer)?;
        if size == 0 || request.len() + size > REQUEST_SIZE {
            return Err(io::ErrorKind::InvalidData.into());
        }
        request.extend_from_slice(&buffer[..size]);
    }
    Ok(String::from_utf8_lossy(&request).into_owned())
}

/// Check that the browser opened the page under a local name.
///
/// # Arguments
/// * `request` - Head of the request.
///
/// # Returns
/// True if the name is a local one.
///
/// # Details
/// A foreign web site can direct its own name to this computer. The browser
/// would then let that site read the picture.
fn is_local_request(request: &str) -> bool {
    let host = request.lines().skip(1).find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("host").then_some(value.trim())
    });
    let Some(host) = host else {
        return false;
    };
    LOCAL_NAMES.iter().any(|name| {
        host.strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
    })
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
fn send_frames(
    stream: &mut TcpStream,
    exchange: &FrameExchange,
) -> io::Result<()> {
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
mod tests {
    use super::*;

    /// Build a frame with one pixel.
    ///
    /// # Arguments
    /// * `red` - Its colour.
    ///
    /// # Returns
    /// The frame.
    fn build_frame(red: u8) -> Frame {
        Frame {
            width: 1,
            height: 1,
            pixel_shape: (1, 1),
            palette: vec![[red, 0, 0]],
            pixels: vec![0],
        }
    }

    /// Send a request.
    ///
    /// # Arguments
    /// * `display` - The display.
    /// * `line` - First line of the request.
    /// * `host` - Name under which the browser knows the server.
    ///
    /// # Returns
    /// The connection.
    fn send_request(display: &WebDisplay, line: &str, host: &str) -> TcpStream {
        let mut stream = TcpStream::connect(display.address).unwrap();
        stream.set_read_timeout(Some(SEND_TIME)).unwrap();
        let request = format!("{line} HTTP/1.1\r\nhost: {host}\r\n\r\n");
        stream.write_all(request.as_bytes()).unwrap();
        stream
    }

    /// Send a request and read the whole answer.
    ///
    /// # Arguments
    /// * `display` - The display.
    /// * `line` - First line of the request.
    /// * `host` - Name under which the browser knows the server.
    ///
    /// # Returns
    /// The answer.
    fn read_answer(display: &WebDisplay, line: &str, host: &str) -> String {
        let mut answer = String::new();
        let mut stream = send_request(display, line, host);
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    /// Verify the page and the refusal of other requests.
    #[test]
    fn verify_answers() {
        let display = WebDisplay::start(0).unwrap();
        let answer = read_answer(&display, "GET /", "localhost:8048");
        assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(answer.ends_with(PAGE));
        for (line, host, status) in [
            ("GET /", "127.0.0.1", "200"),
            ("GET /", "[::1]:80", "200"),
            ("GET /", "example.com", "403"),
            ("GET /", "localhost.example.com", "403"),
            ("GET /frames", "example.com", "403"),
            ("GET /other", "localhost", "404"),
            ("POST /", "localhost", "405"),
        ] {
            let answer = read_answer(&display, line, host);
            assert_eq!(answer[9..12], *status, "{line} {host}");
        }
    }

    /// Verify that every change arrives once, and first the current frame.
    #[test]
    fn verify_frames() {
        let display = WebDisplay::start(0).unwrap();
        display.show_frame(build_frame(1));
        let mut stream = send_request(&display, "GET /frames", "localhost");
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            head.push(byte[0]);
        }
        for red in [1, 2, 3] {
            display.show_frame(build_frame(red));
            display.show_frame(build_frame(red));
            let mut bytes = vec![0; encode_frame(&build_frame(red)).len()];
            stream.read_exact(&mut bytes).unwrap();
            assert_eq!(bytes, encode_frame(&build_frame(red)));
        }
    }
}
