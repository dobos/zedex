//! Tests of the crate `web_display`.

use emulator::keyboard::Key;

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
/// Verify that keys arrive, and only those from our own page.
#[test]
fn verify_keys() {
    let display = WebDisplay::start(0).unwrap();
    let events = "down\tDigit3\t£\ttext\nup\tDigit3";
    for (origin, status) in [
        ("http://example.com", "403"),
        ("http://localhost:3000", "403"),
        ("null", "403"),
        ("http://localhost:80", "200"),
    ] {
        let mut stream = TcpStream::connect(display.address).unwrap();
        let head = format!(
            "POST /keys HTTP/1.1\r\nHost: localhost:80\r\n\
             Origin: {origin}\r\nContent-Length: {}\r\n\r\n",
            events.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        // The body can arrive later than the head.
        thread::sleep(Duration::from_millis(20));
        stream.write_all(events.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert_eq!(answer[9..12], *status, "{origin}");
    }
    let key = Key::Character('£');
    let expected = [KeyEvent::Press(key), KeyEvent::Release(key)];
    assert_eq!(display.take_key_events(), expected);
    assert!(display.take_key_events().is_empty());
}
