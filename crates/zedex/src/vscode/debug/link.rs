//! The connection to an editor.

use std::collections::VecDeque;
use std::io::{self, BufReader};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use serde_json::{Value, json};

use super::framing::{read_message, write_message};
use super::requests::{Action, Request};
use super::responses::{Event, Reply};

/// A protocol link receives requests and sends replies and events.
pub struct ProtocolLink {
    requests: Receiver<Request>,
    /// Requests that have arrived but were not taken yet.
    waiting: VecDeque<Request>,
    /// True if no more requests can come.
    is_closed: bool,
    output: TcpStream,
    /// Number of the last message sent.
    number: i64,
}

impl ProtocolLink {
    /// Create a link.
    ///
    /// # Arguments
    /// * `stream` - The connection. Nothing was read from it yet.
    ///
    /// # Returns
    /// The link.
    ///
    /// # Errors
    /// Fails if the connection does not work.
    pub fn new(stream: TcpStream) -> io::Result<Self> {
        // Many short messages follow each other, and each one is waited for.
        stream.set_nodelay(true)?;
        let output = stream.try_clone()?;
        let (sender, requests) = mpsc::channel();
        thread::spawn(move || {
            let mut input = BufReader::new(stream);
            // After a damaged message, nothing else can be understood.
            while let Ok(Some(message)) = read_message(&mut input) {
                let request = Request::from_message(&message);
                if let Some(request) = request
                    && sender.send(request).is_err()
                {
                    return;
                }
            }
        });
        Ok(Self {
            requests,
            waiting: VecDeque::new(),
            is_closed: false,
            output,
            number: 0,
        })
    }

    /// Check whether there is something to do, without waiting.
    ///
    /// # Returns
    /// True if a request has arrived or the connection has ended.
    pub fn has_work(&mut self) -> bool {
        self.receive_requests();
        self.is_closed || !self.waiting.is_empty()
    }

    /// Check whether the user wants to stop what is going on.
    ///
    /// # Returns
    /// True if the editor has asked for a pause or leaves. The request stays
    /// and is taken later.
    pub fn is_stopping(&mut self) -> bool {
        self.receive_requests();
        let is_stopping = |request: &Request| {
            matches!(
                request.action,
                Ok(Action::Pause | Action::Disconnect { .. })
            )
        };
        self.is_closed || self.waiting.iter().any(is_stopping)
    }

    /// Take the next request and wait for it if necessary.
    ///
    /// # Returns
    /// The request, or nothing if the connection has ended.
    pub fn take_request(&mut self) -> Option<Request> {
        match self.waiting.pop_front() {
            Some(request) => Some(request),
            None => self.requests.recv().ok(),
        }
    }

    /// Answer a request.
    ///
    /// # Arguments
    /// * `request` - The request.
    /// * `reply` - The answer.
    pub fn send_reply(&mut self, request: &Request, reply: &Reply) {
        self.send(reply.build_message(request.number, &request.name));
    }

    /// Tell the editor something.
    ///
    /// # Arguments
    /// * `event` - What has happened.
    pub fn send_event(&mut self, event: &Event) {
        self.send(event.build_message());
    }

    /// Collect the requests that have arrived.
    fn receive_requests(&mut self) {
        loop {
            match self.requests.try_recv() {
                Ok(request) => self.waiting.push_back(request),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.is_closed = true;
                    return;
                }
            }
        }
    }

    /// Number a message and send it.
    ///
    /// # Arguments
    /// * `message` - The message.
    ///
    /// # Details
    /// If the editor is gone, this is noticed when the next request is taken.
    fn send(&mut self, mut message: Value) {
        self.number += 1;
        message["seq"] = json!(self.number);
        let _ = write_message(&mut self.output, &message);
    }
}
