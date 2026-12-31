//! Checks the live display as a browser would use it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const ROM_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third_party/spectrum-roms/48.rom"
);

/// Size of a frame: head, 16 colours and 320 x 240 pixels of 4 bits.
const FRAME_SIZE: usize = 10 + 16 * 3 + 160 * 240;
/// Offset of the pixels in a frame.
const PIXEL_START: usize = 10 + 16 * 3;
/// Offset of the first 8 pixels inside the border.
const SCREEN_START: usize = PIXEL_START + 24 * 160 + 16;

/// An emulator is a running program with a live display.
struct Emulator {
    child: Child,
    /// Closed when it is taken out.
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Emulator {
    /// Start the program.
    ///
    /// # Arguments
    /// * `options` - Options in addition to the ROM and the display.
    ///
    /// # Returns
    /// The running program.
    fn start(options: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_spectrum48"))
            .args(["--rom", ROM_FILE])
            .args(["--display", "web", "--display-port", "0"])
            .args(options)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("driver");
        Self {
            input: child.stdin.take(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        }
    }

    /// Read the address of the display from the output.
    ///
    /// # Returns
    /// The address and port.
    fn read_address(&mut self) -> String {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let address = line.trim().rsplit("http://").next().unwrap();
        address.trim_end_matches('/').to_string()
    }

    /// Open the endless response with the frames.
    ///
    /// # Returns
    /// The connection behind the head of the response.
    fn open_frames(&mut self) -> BufReader<TcpStream> {
        let address = self.read_address();
        open_frames(&address)
    }
}

impl Drop for Emulator {
    /// Stop the program, also when a test fails.
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Open the endless response with the frames.
///
/// # Arguments
/// * `address` - Address and port of the display.
///
/// # Returns
/// The connection behind the head of the response.
fn open_frames(address: &str) -> BufReader<TcpStream> {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    stream
        .write_all(b"GET /frames HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert_eq!(line, "HTTP/1.1 200 OK\r\n");
    while line != "\r\n" {
        line.clear();
        reader.read_line(&mut line).unwrap();
    }
    reader
}
/// Send key events as the page does.
///
/// # Arguments
/// * `address` - Address and port of the display.
/// * `events` - The events, one per line.
fn send_keys(address: &str, events: &str) {
    let mut stream = TcpStream::connect(address).unwrap();
    let request = format!(
        "POST /keys HTTP/1.1\r\nHost: {address}\r\n\
         Origin: http://{address}\r\nContent-Length: {}\r\n\r\n{events}",
        events.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"));
}

/// Read frames until one meets a condition.
///
/// # Arguments
/// * `frames` - The connection.
/// * `is_wanted` - The condition.
///
/// # Returns
/// Number of frames read.
fn wait_for_frame(
    frames: &mut BufReader<TcpStream>,
    is_wanted: &dyn Fn(&[u8]) -> bool,
) -> usize {
    let start = Instant::now();
    let mut count = 0;
    loop {
        let mut frame = vec![0; FRAME_SIZE];
        frames.read_exact(&mut frame).unwrap();
        assert_eq!(frame[..10], [64, 1, 240, 0, 1, 0, 1, 0, 4, 15]);
        count += 1;
        if is_wanted(&frame) {
            return count;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no such frame");
    }
}

/// Verify that changes made in the debugger show at once.
#[test]
fn verify_paused_machine() {
    let mut emulator =
        Emulator::start(&["--debug", "console", "--speed", "full"]);
    let mut frames = emulator.open_frames();
    let commands = b"cycles #10500000\npoke 4000 F0\nset ula.border 1\n";
    let input = emulator.input.as_mut().unwrap();
    input.write_all(commands).unwrap();
    wait_for_frame(&mut frames, &|frame| {
        frame[PIXEL_START] == 0x11
            && frame[SCREEN_START..SCREEN_START + 4] == [0, 0, 0x77, 0x77]
    });
    drop(emulator.input.take());
    assert!(emulator.child.wait().unwrap().success());
}

/// Verify that the ROM executes what was typed in the browser.
#[test]
fn verify_browser_keyboard() {
    let mut emulator = Emulator::start(&["--ula", "on"]);
    let address = emulator.read_address();
    let mut frames = open_frames(&address);
    // The copyright message appears at the left of the last line.
    let message_start = SCREEN_START + 184 * 160;
    wait_for_frame(&mut frames, &|frame| {
        // During the memory test the screen is not white.
        frame[PIXEL_START..message_start]
            .iter()
            .all(|byte| *byte == 0x77)
            && frame[message_start..message_start + 4 * 160]
                .iter()
                .any(|byte| *byte != 0x77)
    });
    thread::sleep(Duration::from_millis(100));
    // BORDER 1: BORDER 2. The colon needs Shift in the browser.
    for (place, name) in [
        ("KeyB", "b"),
        ("Digit1", "1"),
        ("ShiftLeft", "Shift"),
        ("Semicolon", ":"),
        ("KeyB", "b"),
        ("Digit2", "2"),
        ("Enter", "Enter"),
    ] {
        send_keys(&address, &format!("down\t{place}\t{name}\ttext"));
        if place != "ShiftLeft" {
            send_keys(&address, &format!("up\t{place}"));
        }
        if place == "Semicolon" {
            send_keys(&address, "up\tShiftLeft");
        }
        thread::sleep(Duration::from_millis(150));
    }
    wait_for_frame(&mut frames, &|frame| frame[PIXEL_START] == 0x22);
}

/// Verify the speed of the real machine without a debugger.
#[test]
fn verify_real_time() {
    let start = Instant::now();
    let mut emulator = Emulator::start(&["--cycles", "7000000"]);
    let mut frames = emulator.open_frames();
    // The ROM clears the screen after the memory test.
    wait_for_frame(&mut frames, &|frame| frame[PIXEL_START] == 0x77);
    assert!(emulator.child.wait().unwrap().success());
    // One frame less than 2 seconds, because the last one is not awaited.
    assert!(start.elapsed() > Duration::from_millis(1900));
}

/// Verify that full speed has no delays, with a display and without.
#[test]
fn verify_full_speed() {
    let start = Instant::now();
    let options = ["--cycles", "70000000", "--speed", "full"];
    let mut emulator = Emulator::start(&options);
    assert!(emulator.child.wait().unwrap().success());
    assert!(
        start.elapsed() < Duration::from_secs(15),
        "20 s of a machine"
    );
}

/// Verify that `type` keeps real speed and that `basic` can be paused.
#[test]
fn verify_typing_in_real_time() {
    let options = ["--debug", "wait", "--debug-port", "0"];
    let mut emulator = Emulator::start(&options);
    let mut line = String::new();
    while !line.contains("listens on") {
        line.clear();
        emulator.output.read_line(&mut line).unwrap();
    }
    let address = line.trim().rsplit(' ').next().unwrap();
    let mut stream = TcpStream::connect(address).unwrap();

    let start = Instant::now();
    stream.write_all(b"type 12345\nbasic PRINT 1\n").unwrap();
    thread::sleep(Duration::from_millis(1300));
    // The ROM is still busy with its memory test.
    stream.write_all(b"pause\nquit\n").unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    assert!(start.elapsed() > Duration::from_millis(950));
    assert!(reply.contains("! paused\n"), "{reply}");
    assert!(emulator.child.wait().unwrap().success());
}

/// Verify that a machine without video device is reported.
#[test]
fn verify_missing_video() {
    let mut emulator = Emulator::start(&["--ula", "off"]);
    assert_eq!(emulator.child.wait().unwrap().code(), Some(1));
}
