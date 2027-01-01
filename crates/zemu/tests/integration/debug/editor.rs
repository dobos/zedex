//! Talks to the debugger of a 48K Spectrum as VS Code does.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{Value, json};
use zasm::assembler::assemble;
use zasm::debug_file::build_debug_file;
use zasm::results::ResultPaths;
use zasm::target::build_tape;
use zcc::checker::Checker;
use zcc::directives::Definitions;
use zcc::lowering::translate_program;
use zcc::results::{ResultSettings, write_files};
use zemu::debug::{DebugMode, debug_machine};
use zemu::host::files::FileAccess;
use zemu::machine::Machine;
use zemu::target::platform::spectrum::device::tape::{TapeDrive, TapeTool};
use zemu::target::platform::spectrum::model::Model;
use zemu::target::platform::spectrum::model::spectrum48::SPECTRUM_48;
use zemu::target::platform::spectrum::model::spectrum128::SPECTRUM_128;
use zemu::target::platform::spectrum::rom::basic48::basic::BasicTool;

const ROM_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third_party/spectrum-roms/48.rom"
);

/// The program that is debugged. The tests know its lines.
const SOURCE: &str = "\
org 0x8000
macro twice
    INC A
    INC A
end macro
main:
    LD HL,0x1234
    CALL work
    twice
    NOP
wait:
    HALT
    JR wait
proc work
    LD HL,0x5678
    LD BC,0
.again:
    DEC BC
    LD A,B
    OR C
    JR NZ,.again
    RET
end proc
";

/// A program for the 128 that calls the same address in two banks.
const BANK_SOURCE: &str = "\
org 0x8000
main:
    LD BC,0x7FFD
    LD A,0x13
    OUT (C),A
    CALL 0xC123
    LD A,0x14
    OUT (C),A
    CALL 0xC123
    JR main
";

/// A compiled program. The tests know its lines, too.
const COMPILED_SOURCE: &str = "\
[at(0x8000), size(0x1000), default]
section PROGRAM; struct Ball { u8 x; i16 speed; Ball* next; }
Ball[2] balls;
u8[300] row;
u8 a = 7;
const char* title = \"Hello\";
void main() {
    u8 count = 2;
    bool is_ready = true;
    char letter = 'A';
    balls[1].speed = -5;
    balls[0].next = &balls[1];
    Ball* ball = &balls[0];
    row[250] = 9;
    for (u8 round = 0; round < 3; round++) {
        count++;
    }
    a = count;
}
";

/// A compiled program with function pointers. The address of `mix` is in IX
/// during the call, because its arguments need the other registers. `load`
/// gets a value in IX.
const POINTER_SOURCE: &str = "\
[at(0x8000), size(0x1000), default] section PROGRAM;
function u8 change_callback(u8 value);
function u16 mix_callback(u16 a, u16 b, u16 c);
u16 total;
u8 double(u8 value) {
    return value + value;
}
u16 mix(u16 a, u16 b, u16 c) {
    return a + b + c;
}
naked void load([register(IX)] u16 address) {
    asm {
        RET
    }
}
void apply(change_callback change, mix_callback join) {
    u8 count = 5;
    count = change(count);
    total = join(count, 2, 3);
    load(0x1234);
    total++;
}
void main() {
    apply(double, mix);
}
";

/// A compiled program with functions that are inserted. The first one has no
/// argument, so its line begins with the inserted code.
const INSERTED_SOURCE: &str = "\
[at(0x8000), size(0x1000), default] section PROGRAM;
u8 a;
[destroys(B)]
naked inline void wait([register(B)] u8 rounds) {
    asm {
    .next:
        DJNZ .next
    }
}
[destroys(AF)]
naked inline u8 double([register(A)] u8 value) {
    asm { ADD A,A }
}
[destroys(A)] naked inline u8 read() {
    asm { LD A,7 }
}
void main() {
    while (true) {
        a = read();
        wait(3);
        a = double(5);
        wait(4);
        a++;
    }
}
";

/// A compiled program with strings. The tests know its lines, too.
const STRING_SOURCE: &str = "\
[at(0x8000), size(0x1000), default] section PROGRAM;
str[6] planet = \"Mars\";
str[2][4] rows = { \"one\", \"two\" };
const str NAME = \"Ada\";
u8 a;
void change(str line, const str text) {
    line[0] = text[0];
    a++;
}
void main() {
    change(planet, NAME);
    change(rows[1], NAME);
}
";

/// An editor sends requests and keeps the events that arrive.
struct Editor {
    input: BufReader<TcpStream>,
    output: TcpStream,
    events: Vec<Value>,
    number: i64,
    emulator: JoinHandle<Machine>,
}

impl Editor {
    /// Start an emulator with 48K and connect to it.
    ///
    /// # Returns
    /// The editor.
    fn connect() -> Self {
        Self::connect_to(SPECTRUM_48, &["48"])
    }

    /// Start an emulator and connect to it.
    ///
    /// # Arguments
    /// * `model` - The model that it emulates.
    /// * `roms` - Names of its ROMs without the ending.
    ///
    /// # Returns
    /// The editor.
    fn connect_to(model: Model, roms: &[&str]) -> Self {
        let roms: Vec<Vec<u8>> = roms
            .iter()
            .map(|name| fs::read(ROM_FILE.replace("48", name)).unwrap())
            .collect();
        let rom = roms.concat();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let emulator = thread::spawn(move || {
            let mut machine = model.build_machine(rom).unwrap();
            let files = FileAccess::default();
            let drive = TapeDrive::connect(&mut machine, &files);
            debug_machine(
                machine,
                vec![
                    Box::new(TapeTool::new(drive)),
                    Box::new(BasicTool::new(model.frame_length)),
                ],
                &[],
                DebugMode::Wait(port),
                None,
                &files,
            )
            .unwrap()
        });
        let stream = (0..100)
            .find_map(|_| {
                thread::sleep(Duration::from_millis(20));
                TcpStream::connect(("127.0.0.1", port)).ok()
            })
            .expect("connection");
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        Self {
            input: BufReader::new(stream.try_clone().unwrap()),
            output: stream,
            events: Vec::new(),
            number: 0,
            emulator,
        }
    }

    /// Read the next message.
    ///
    /// # Returns
    /// The message.
    fn read_message(&mut self) -> Value {
        let mut header = String::new();
        self.input.read_line(&mut header).unwrap();
        let size = header.trim().strip_prefix("Content-Length: ").unwrap();
        self.input.read_line(&mut String::new()).unwrap();
        let mut bytes = vec![0; size.parse().unwrap()];
        self.input.read_exact(&mut bytes).unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    /// Send a request and wait for its reply.
    ///
    /// # Arguments
    /// * `name` - Name of the request.
    /// * `arguments` - Its arguments.
    ///
    /// # Returns
    /// The whole reply.
    fn ask(&mut self, name: &str, arguments: Value) -> Value {
        self.number += 1;
        let text = json!({
            "seq": self.number, "type": "request", "command": name,
            "arguments": arguments
        })
        .to_string();
        write!(self.output, "Content-Length: {}\r\n\r\n{text}", text.len())
            .unwrap();
        loop {
            let message = self.read_message();
            if message["type"] == "event" {
                self.events.push(message);
                continue;
            }
            assert_eq!(message["request_seq"], self.number);
            assert_eq!(message["command"], name);
            return message;
        }
    }

    /// Send a request that must succeed.
    ///
    /// # Arguments
    /// * `name` - Name of the request.
    /// * `arguments` - Its arguments.
    ///
    /// # Returns
    /// The body of the reply.
    fn request(&mut self, name: &str, arguments: Value) -> Value {
        let mut reply = self.ask(name, arguments);
        assert_eq!(reply["success"], true, "{name}: {reply}");
        reply["body"].take()
    }

    /// Wait for an event.
    ///
    /// # Arguments
    /// * `name` - Name of the event. Earlier events are skipped.
    ///
    /// # Returns
    /// Its body.
    fn wait_for(&mut self, name: &str) -> Value {
        loop {
            let mut event = if self.events.is_empty() {
                self.read_message()
            } else {
                self.events.remove(0)
            };
            if event["event"] == name {
                return event["body"].take();
            }
        }
    }

    /// Launch a program and set breakpoints.
    ///
    /// # Arguments
    /// * `program` - The program.
    /// * `lines` - Lines of the breakpoints.
    /// * `is_stopping` - True to stop at the first instruction.
    fn start_program(
        &mut self,
        program: &Program,
        lines: &[usize],
        is_stopping: bool,
    ) {
        self.request("initialize", json!({"adapterID": "zedex"}));
        let arguments =
            json!({"program": program.tape, "stopOnEntry": is_stopping});
        self.request("launch", arguments);
        self.wait_for("initialized");
        self.set_breakpoints(program, lines);
        self.request("configurationDone", json!({}));
    }

    /// Set the breakpoints of a program.
    ///
    /// # Arguments
    /// * `program` - The program.
    /// * `lines` - The lines.
    ///
    /// # Returns
    /// The breakpoints as the debugger describes them.
    fn set_breakpoints(&mut self, program: &Program, lines: &[usize]) -> Value {
        let lines: Vec<Value> =
            lines.iter().map(|line| json!({"line": line})).collect();
        let mut body = self.request(
            "setBreakpoints",
            json!({"source": {"path": program.source}, "breakpoints": lines}),
        );
        body["breakpoints"].take()
    }

    /// Set the breakpoints that the user types.
    ///
    /// # Arguments
    /// * `texts` - What the user types.
    ///
    /// # Returns
    /// The breakpoints as the debugger describes them.
    fn type_breakpoints(&mut self, texts: &[&str]) -> Value {
        let texts: Vec<Value> =
            texts.iter().map(|text| json!({"name": text})).collect();
        let arguments = json!({"breakpoints": texts});
        let mut body = self.request("setFunctionBreakpoints", arguments);
        body["breakpoints"].take()
    }

    /// Take a step or run, and wait until the machine stops.
    ///
    /// # Arguments
    /// * `name` - Name of the request.
    ///
    /// # Returns
    /// The reason, and the line of each frame, 0 for one without source.
    fn go(&mut self, name: &str) -> (String, Vec<u64>) {
        self.request(name, json!({"threadId": 1}));
        self.wait_for_stop()
    }

    /// Wait until the machine stops.
    ///
    /// # Returns
    /// The same as `go`.
    fn wait_for_stop(&mut self) -> (String, Vec<u64>) {
        let event = self.wait_for("stopped");
        let reason = event["reason"].as_str().unwrap().to_string();
        let frames = self.list_frames();
        let lines = frames.iter().map(|frame| frame["line"].as_u64().unwrap());
        (reason, lines.collect())
    }

    /// List all frames.
    ///
    /// # Returns
    /// The frames.
    fn list_frames(&mut self) -> Vec<Value> {
        let body = self.request("stackTrace", json!({"threadId": 1}));
        let frames = body["stackFrames"].as_array().unwrap().clone();
        assert_eq!(body["totalFrames"], frames.len());
        frames
    }

    /// Get the registers of a frame.
    ///
    /// # Arguments
    /// * `frame` - The frame.
    ///
    /// # Returns
    /// The title, and a text such as `HL=0x1234 (4660)` for each register.
    fn list_registers(&mut self, frame: &Value) -> (String, Vec<String>) {
        let body = self.request("scopes", json!({"frameId": frame["id"]}));
        let scope = &body["scopes"][0];
        let group = scope["variablesReference"].clone();
        let title = scope["name"].as_str().unwrap().to_string();
        (title, self.list_variables(&group))
    }

    /// Get the values on the stack from a frame on.
    ///
    /// # Arguments
    /// * `frame` - The frame.
    ///
    /// # Returns
    /// A text such as `0x8FFE=0x8006 (32774)` for each value.
    fn list_stack(&mut self, frame: &Value) -> Vec<String> {
        let body = self.request("scopes", json!({"frameId": frame["id"]}));
        let scope = &body["scopes"][1];
        assert_eq!(scope["name"], "Stack");
        self.list_variables(&scope["variablesReference"].clone())
    }

    /// Get the memories that a frame sees.
    ///
    /// # Arguments
    /// * `frame` - The frame.
    ///
    /// # Returns
    /// A text such as `C000=3` for each part of the addresses.
    fn list_memories(&mut self, frame: &Value) -> Vec<String> {
        let body = self.request("scopes", json!({"frameId": frame["id"]}));
        let scope = &body["scopes"][2];
        assert_eq!(scope["name"], "Visible memory");
        self.list_variables(&scope["variablesReference"].clone())
    }

    /// Get the variables of a group.
    ///
    /// # Arguments
    /// * `group` - Number of the group.
    ///
    /// # Returns
    /// A text for each variable.
    fn list_variables(&mut self, group: &Value) -> Vec<String> {
        let arguments = json!({"variablesReference": group});
        let body = self.request("variables", arguments);
        let variables = body["variables"].as_array().unwrap().iter();
        variables
            .map(|variable| {
                let text = |name: &str| variable[name].as_str().unwrap();
                format!("{}={}", text("name"), text("value"))
            })
            .collect()
    }

    /// Enter a command in the debug console.
    ///
    /// # Arguments
    /// * `text` - The command.
    ///
    /// # Returns
    /// The text that it shows, or the reason why it failed.
    fn enter(&mut self, text: &str) -> String {
        self.events.retain(|event| event["event"] != "output");
        let reply = self.ask(
            "evaluate",
            json!({"expression": text, "context": "repl", "frameId": 0}),
        );
        if reply["success"] == false {
            return reply["message"].as_str().unwrap().to_string();
        }
        let is_output = |event: &&Value| event["event"] == "output";
        let outputs = self.events.iter().filter(is_output);
        outputs
            .map(|event| event["body"]["output"].as_str().unwrap())
            .collect()
    }

    /// Get the value of a watched expression.
    ///
    /// # Arguments
    /// * `text` - The expression.
    /// * `frame` - Number of the frame.
    ///
    /// # Returns
    /// The value, or the reason why there is none.
    fn read_value(&mut self, text: &str, frame: usize) -> String {
        let reply = self.ask(
            "evaluate",
            json!({"expression": text, "context": "watch", "frameId": frame}),
        );
        let result = if reply["success"] == true {
            &reply["body"]["result"]
        } else {
            &reply["message"]
        };
        result.as_str().unwrap().to_string()
    }

    /// Change a variable.
    ///
    /// # Arguments
    /// * `frame` - Number of the frame.
    /// * `scope` - Number of the group in this frame.
    /// * `name` - Name of the variable.
    /// * `value` - The new value.
    ///
    /// # Returns
    /// The value that is shown, or the reason why it cannot be changed.
    fn change(
        &mut self,
        frame: usize,
        scope: usize,
        name: &str,
        value: &str,
    ) -> String {
        let body = self.request("scopes", json!({"frameId": frame}));
        let group = &body["scopes"][scope]["variablesReference"];
        let reply = self.ask(
            "setVariable",
            json!({"variablesReference": group, "name": name, "value": value}),
        );
        let result = if reply["success"] == true {
            &reply["body"]["value"]
        } else {
            &reply["message"]
        };
        result.as_str().unwrap().to_string()
    }

    /// End the emulator.
    ///
    /// # Returns
    /// The machine in its last state.
    fn quit(mut self) -> Machine {
        self.request("disconnect", json!({}));
        self.emulator.join().unwrap()
    }
}

/// A program is an assembled source with its files.
struct Program {
    source: PathBuf,
    tape: PathBuf,
}

/// Assemble the test program.
///
/// # Arguments
/// * `name` - Name of the directory for its files.
///
/// # Returns
/// The program.
fn build_program(name: &str) -> Program {
    assemble_program(name, SOURCE)
}

/// Assemble a program.
///
/// # Arguments
/// * `name` - Name of the directory for its files.
/// * `text` - Its source.
///
/// # Returns
/// The program.
fn assemble_program(name: &str, text: &str) -> Program {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&directory).unwrap();
    let source = directory.join("test.asm");
    fs::write(&source, text).unwrap();
    let program = assemble(&source, &|path| fs::read(path)).unwrap();
    let tape = source.with_extension("tap");
    fs::write(&tape, build_tape("test", &program).unwrap()).unwrap();
    let debug_file = source.with_extension("dbg");
    fs::write(debug_file, build_debug_file(&program, true)).unwrap();
    Program { source, tape }
}

/// Compile a test program.
///
/// # Arguments
/// * `name` - Name of the directory for its files.
/// * `text` - Its source.
/// * `has_assembly` - True to write the assembly, too.
///
/// # Returns
/// The program.
fn compile_program(name: &str, text: &str, has_assembly: bool) -> Program {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&directory).unwrap();
    let source = directory.join("balls.zc");
    fs::write(&source, text).unwrap();
    let tape = source.with_extension("tap");
    let settings = ResultSettings {
        paths: ResultPaths {
            tap: Some(tape.clone()),
            debug_file: Some(source.with_extension("dbg")),
            ..ResultPaths::default()
        },
        assembly: has_assembly.then(|| source.with_extension("asm")),
        ..ResultSettings::default()
    };
    let program =
        zcc::program::Program::read(&source, &Definitions::default(), &[])
            .unwrap();
    assert!(!program.has_errors());
    let translation = translate_program(&Checker::check(&program));
    write_files(&translation, &settings).unwrap();
    Program { source, tape }
}

/// Describe a stop for comparisons.
///
/// # Arguments
/// * `reason` - The reason in the protocol.
/// * `lines` - Lines of the first frames.
///
/// # Returns
/// Both, with owned texts.
fn build_stop(reason: &str, lines: &[u64]) -> (String, Vec<u64>) {
    (reason.to_string(), lines.to_vec())
}

/// Leave out the frames of the ROM at the end.
///
/// # Arguments
/// * `stop` - A stop as `Editor::go` returns it.
///
/// # Returns
/// The same with the frames that have a source.
fn skip_rom(stop: (String, Vec<u64>)) -> (String, Vec<u64>) {
    let (reason, lines) = stop;
    (reason, lines.into_iter().filter(|line| *line > 0).collect())
}

/// Verify a launch, stepping, macros, frames and registers.
#[test]
fn verify_stepping() {
    let program = build_program("stepping");
    let mut editor = Editor::connect();
    editor.start_program(&program, &[], true);
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("entry", &[7]));
    let frame = editor.list_frames().remove(0);
    assert_eq!(frame["name"], "main");
    assert_eq!(frame["source"]["path"], json!(program.source));

    assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[8]));
    assert_eq!(skip_rom(editor.go("stepIn")), build_stop("step", &[15, 8]));
    assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[16, 8]));

    let frames = editor.list_frames();
    assert_eq!(frames[0]["name"], "work");
    let (title, registers) = editor.list_registers(&frames[0]);
    assert_eq!(title, "Registers");
    assert!(registers.contains(&"HL=0x5678 (22136)".to_string()));
    let (title, registers) = editor.list_registers(&frames[1]);
    assert_eq!(title, "Registers before the call");
    assert!(registers.contains(&"HL=0x1234 (4660)".to_string()));
    assert!(registers.contains(&"PC=0x8003 main+3".to_string()));
    let stack = editor.list_stack(&frames[0]);
    let top = "=0x8006 (32774) returns to 8006 main+6";
    assert!(stack[0].contains(top), "{}", stack[0]);
    assert!(stack[0].ends_with("<- sp"), "{}", stack[0]);
    // The part of the caller begins behind the return address.
    assert_eq!(editor.list_stack(&frames[1])[0], stack[1]);

    assert_eq!(skip_rom(editor.go("stepOut")), build_stop("step", &[9]));
    // The first step only enters the macro, which has a frame of its own.
    assert_eq!(skip_rom(editor.go("stepIn")), build_stop("step", &[3, 9]));
    assert_eq!(editor.list_frames()[0]["name"], "macro in main");
    assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[4, 9]));
    // The numbers of the last stop have gone.
    let reply = editor.ask("variables", json!({"variablesReference": 1}));
    assert_eq!(reply["success"], false);
    editor.quit();
}

/// Verify breakpoints, also those that are set while the machine runs.
#[test]
fn verify_breakpoints() {
    let program = build_program("breakpoints");
    let mut editor = Editor::connect();
    editor.start_program(&program, &[7, 18], false);
    // The first instruction can have a breakpoint, too.
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[7]));
    assert_eq!(
        skip_rom(editor.go("next")),
        build_stop("step", &[8]),
        "a step"
    );
    assert_eq!(
        skip_rom(editor.go("next")),
        build_stop("breakpoint", &[18, 8])
    );

    // Line 5 has no code, so the next one with code is taken.
    let breakpoints = editor.set_breakpoints(&program, &[5, 99]);
    assert_eq!(breakpoints[0]["verified"], true);
    assert_eq!(breakpoints[0]["line"], 7);
    assert_eq!(breakpoints[1]["verified"], false);

    // A breakpoint in a macro stops there, and one at its use stops outside.
    editor.set_breakpoints(&program, &[3]);
    let stop = editor.go("continue");
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[3, 9]));
    assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[4, 9]));
    editor.set_breakpoints(&program, &[]);

    // Now nothing is in the way, and the program waits for ever.
    editor.request("continue", json!({"threadId": 1}));
    let threads = editor.request("threads", json!({}));
    assert_eq!(threads["threads"][0]["name"], "Z80");
    let reply = editor.ask("next", json!({"threadId": 1}));
    assert_eq!(reply["success"], false);
    editor.set_breakpoints(&program, &[13]);
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[13]));

    editor.set_breakpoints(&program, &[]);
    editor.request("continue", json!({"threadId": 1}));
    let (reason, _) = editor.go("pause");
    assert_eq!(reason, "pause");
    editor.quit();
}

/// Verify that a step over a call survives requests that come meanwhile.
#[test]
fn verify_interrupted_step() {
    let program = build_program("interrupted");
    let mut editor = Editor::connect();
    editor.start_program(&program, &[8], false);
    editor.wait_for_stop();
    // The routine takes 1.7 million T-states.
    editor.request("next", json!({"threadId": 1}));
    for _ in 0..5 {
        editor.request("threads", json!({}));
        editor.set_breakpoints(&program, &[]);
    }
    assert_eq!(skip_rom(editor.wait_for_stop()), build_stop("step", &[9]));

    // The macro is passed over as a whole.
    assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[10]));
    let reply = editor.ask("evaluate", json!({"expression": "x"}));
    assert_eq!(reply["success"], false);
    editor.quit();
}

/// Verify commands in the console, and what the editor learns from them.
#[test]
fn verify_commands() {
    let program = build_program("commands");
    let mut editor = Editor::connect();
    editor.request("initialize", json!({"supportsInvalidatedEvent": true}));
    editor.request("launch", json!({"program": program.tape}));
    editor.wait_for("initialized");
    editor.set_breakpoints(&program, &[16]);
    editor.request("configurationDone", json!({}));
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[16, 8]));

    let text = editor.enter("calls");
    assert!(text.contains("work  called from 8003 main+3"), "{text}");
    editor.wait_for("invalidated");
    assert!(editor.enter("frobnicate").contains("unknown command"));
    assert!(editor.enter("!ls").contains("only in zdb"));
    assert!(editor.enter("up").contains("in the call stack"));
    assert!(editor.enter("detach").contains("has started this emulator"));

    // A command that runs the machine shows the editor the new place.
    let text = editor.enter("step");
    assert!(text.contains("+10 T-states"), "{text}");
    assert_eq!(
        skip_rom(editor.wait_for_stop()),
        build_stop("step", &[18, 8])
    );
    let frame = editor.list_frames().remove(0);
    let (_, registers) = editor.list_registers(&frame);
    let time = "T-states=10 since the last stop".to_string();
    assert!(registers.contains(&time), "{registers:?}");
    let text = editor.enter("step\npeek main\nfrobnicate");
    assert!(text.contains("> peek main\n8000: 21 (#33)\n"), "{text}");
    assert!(text.contains("! unknown command"), "{text}");
    assert_eq!(
        skip_rom(editor.wait_for_stop()),
        build_stop("step", &[19, 8])
    );

    // Breakpoints of the console work, but do not belong to the file.
    editor.enter("break main+6");
    editor.set_breakpoints(&program, &[]);
    assert_eq!(editor.enter("run"), "");
    editor.wait_for("continued");
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[9]));
    editor.enter("delete all");

    // The running machine takes commands, too.
    editor.enter("run");
    editor.wait_for("continued");
    assert!(editor.enter("peek main").contains("8000: 21"));
    assert!(editor.enter("run").contains("running already"));
    editor.enter("pause");
    assert_eq!(editor.wait_for_stop().0, "pause");

    editor.enter("quit");
    editor.wait_for("terminated");
    editor.emulator.join().unwrap();
}

/// Verify that `tape run` loads another program and moves the breakpoints.
#[test]
fn verify_another_program() {
    let program = build_program("first");
    let other = build_program("second");
    let mut editor = Editor::connect();
    editor.start_program(&program, &[], true);
    editor.wait_for_stop();
    let breakpoints = editor.set_breakpoints(&other, &[7]);
    assert_eq!(breakpoints[0]["verified"], false);
    let number = &breakpoints[0]["id"];

    editor.enter(&format!("tape run {}", other.tape.display()));
    let event = editor.wait_for("breakpoint");
    assert_eq!(event["breakpoint"]["id"], *number);
    assert_eq!(event["breakpoint"]["verified"], true);
    editor.wait_for("continued");
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[7]));
    let frame = editor.list_frames().remove(0);
    assert_eq!(frame["source"]["path"], json!(other.source));

    // A pause ends a command that takes long.
    editor.number += 1;
    let command = json!({
        "seq": editor.number, "type": "request", "command": "evaluate",
        "arguments": {"expression": "until 1", "context": "repl"}
    })
    .to_string();
    let size = command.len();
    write!(editor.output, "Content-Length: {size}\r\n\r\n{command}").unwrap();
    editor.wait_for("continued");
    editor.number += 1;
    let pause = json!({
        "seq": editor.number, "type": "request", "command": "pause"
    })
    .to_string();
    let size = pause.len();
    write!(editor.output, "Content-Length: {size}\r\n\r\n{pause}").unwrap();
    editor.wait_for("stopped");
    assert_eq!(editor.read_message()["command"], "pause");
    editor.quit();
}

/// Verify that the user learns when a program wants a tape.
#[test]
fn verify_medium() {
    let program = build_program("medium");
    let mut editor = Editor::connect();
    editor.start_program(&program, &[], true);
    editor.wait_for_stop();
    editor.enter("tape eject\nreset\nbasic LOAD \"test\"");
    let event = editor.wait_for("stopped");
    let text = event["text"].as_str().unwrap();
    assert!(text.contains("wants to load from tape"), "{text}");
    let event = editor.wait_for("zedex.mediumWanted");
    assert_eq!(event["text"], text);
    // The tape with this name is next to the last one.
    assert_eq!(event["command"], "tape play ");
    assert_eq!(event["file"], json!(program.tape));
    assert_eq!(event["isSaving"], false);
    let command = format!("tape play {}", program.tape.display());

    editor.set_breakpoints(&program, &[7]);
    editor.enter("eject");
    editor.enter(&format!("{command}\nrun"));
    editor.wait_for("continued");
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[7]));
    editor.quit();
}

/// Verify completions, watched values and changes.
#[test]
fn verify_values() {
    let program = build_program("values");
    let mut editor = Editor::connect();
    editor.start_program(&program, &[17], false);
    editor.wait_for_stop();
    let mut complete = |text: &str| -> Vec<String> {
        let place = json!({"text": text, "column": text.len() + 1});
        let body = editor.request("completions", place);
        let targets = body["targets"].as_array().unwrap().iter();
        let words = targets
            .map(|target| format!("{} {}", target["label"], target["length"]));
        words.collect()
    };
    assert_eq!(complete("tape ej"), ["\"eject\" 2"]);
    assert_eq!(complete("break wo"), ["\"work\" 2"]);

    assert_eq!(editor.read_value("hl", 0), "0x5678 (22136)");
    assert_eq!(editor.read_value("HL", 1), "0x1234 (4660)");
    assert_eq!(editor.read_value("main+3", 0), "0x8003 (32771)");
    let value = "0x21 (33), word 0x3421 (13345)";
    assert_eq!(editor.read_value("(main)", 0), value);
    editor.enter("set ix 8001");
    assert_eq!(editor.read_value("( ix - 1 )", 0), value);
    assert!(editor.read_value("nothing", 0).contains("neither"));

    assert_eq!(editor.change(0, 0, "HL", "work"), "0x800C (32780) work");
    assert_eq!(editor.change(0, 0, "A", "0x41 (65) 'A'"), "0x41 (65) 'A'");
    assert!(editor.change(0, 0, "A", "100").contains("too large"));
    assert!(editor.change(0, 0, "T-states", "1").contains("cannot"));
    assert!(editor.change(1, 0, "HL", "1").contains("current routine"));
    let frames = editor.list_frames();
    let stack = editor.list_stack(&frames[0]);
    let name = stack[0].split('=').next().unwrap().to_string();
    let value = editor.change(0, 1, &name, "main");
    assert!(value.starts_with("0x8000 (32768) returns to"), "{value}");

    // Changing one flag must keep the others.
    editor.enter("set f 82");
    let body = editor.request("scopes", json!({"frameId": 0}));
    let group = &body["scopes"][0]["variablesReference"];
    let body =
        editor.request("variables", json!({"variablesReference": group}));
    let flags = &body["variables"][1];
    assert_eq!(flags["name"], "F");
    let flags = &flags["variablesReference"];
    for (value, shown) in [("1", "0x83 S N C"), ("0", "0x82 S N")] {
        let reply = editor.request(
            "setVariable",
            json!({"variablesReference": flags, "name": "C", "value": value}),
        );
        assert_eq!(reply["value"], value);
        assert_eq!(editor.read_value("f", 0), shown);
    }
    assert_eq!(editor.change(0, 0, "PC", "main"), "0x8000 main");
    assert_eq!(editor.list_frames()[0]["line"], 7);
    let machine = editor.quit();
    assert_eq!(machine.cpu.registers.get_hl(), 0x800C);
}

/// Verify that an editor can leave the machine running and come back.
#[test]
fn verify_attaching() {
    let program = build_program("attaching");
    let mut editor = Editor::connect();
    let address = editor.output.peer_addr().unwrap();
    editor.start_program(&program, &[7], false);
    editor.wait_for_stop();
    editor.request("disconnect", json!({"terminateDebuggee": false}));

    let stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    editor.input = BufReader::new(stream.try_clone().unwrap());
    editor.output = stream;
    editor.events.clear();
    editor.request("initialize", json!({}));
    editor.request("attach", json!({"stopOnEntry": true}));
    editor.wait_for("initialized");
    editor.request("configurationDone", json!({}));
    assert_eq!(editor.wait_for_stop().0, "entry");
    editor.set_breakpoints(&program, &[13]);
    let stop = editor.go("continue");
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[13]));
    let machine = {
        editor.request("disconnect", json!({"terminateDebuggee": true}));
        editor.emulator.join().unwrap()
    };
    assert!(machine.get_clock() > 0);
}

/// Verify that a wrong program is refused with a reason.
#[test]
fn verify_wrong_program() {
    let mut editor = Editor::connect();
    editor.request("initialize", json!({}));
    for (path, reason) in [
        ("missing.tap", "missing.tap"),
        ("program.txt", "this machine cannot start program.txt"),
    ] {
        let reply = editor.ask("launch", json!({"program": path}));
        assert_eq!(reply["success"], false);
        let message = reply["message"].as_str().unwrap();
        assert!(message.contains(reason), "{message}");
    }
    editor.quit();
}

/// Verify a compiled program: where it begins, its lines and breakpoints.
#[test]
fn verify_compiled_lines() {
    let program = compile_program("compiled_lines", COMPILED_SOURCE, true);
    let mut editor = Editor::connect();
    // The first statement, because `count` has no place before that.
    editor.start_program(&program, &[16], true);
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("entry", &[8]));
    assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[9]));
    let stop = editor.go("continue");
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[16]));
    let frame = editor.list_frames().remove(0);
    assert_eq!(frame["name"], "main");
    assert_eq!(frame["source"]["path"], json!(program.source));
    // The line of the loop has a stop of its own in each round.
    assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[15]));
    assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[16]));

    // The same place in the assembly, and back.
    let text = editor.enter("level switch");
    assert!(text.starts_with("lines of the assembly"), "{text}");
    editor.wait_for_stop();
    let frame = editor.list_frames().remove(0);
    assert_eq!(frame["source"]["name"], "balls.asm");
    assert!(editor.read_value("a", 0).starts_with("0x"));
    editor.enter("level switch");
    assert_eq!(skip_rom(editor.wait_for_stop()), build_stop("step", &[16]));
    editor.quit();
}

/// Verify a start at a breakpoint in the first line, and that the assembly
/// is not offered if nobody has written it.
#[test]
fn verify_compiled_start() {
    let program = compile_program("compiled_start", COMPILED_SOURCE, false);
    let mut editor = Editor::connect();
    editor.start_program(&program, &[7], true);
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("entry", &[7]));
    let reason = editor.enter("level assembly");
    assert!(reason.contains("--assembly"), "{reason}");
    assert_eq!(editor.list_frames()[0]["line"], 7);
    editor.quit();
}

/// Verify the variables of a compiled program: groups, parts and changes.
#[test]
fn verify_compiled_variables() {
    let program = compile_program("compiled_variables", COMPILED_SOURCE, false);
    let mut editor = Editor::connect();
    editor.start_program(&program, &[18], false);
    editor.wait_for_stop();
    let body = editor.request("scopes", json!({"frameId": 0}));
    let scopes = body["scopes"].as_array().unwrap();
    let names: Vec<_> = scopes.iter().map(|scope| &scope["name"]).collect();
    assert_eq!(
        names[..3],
        ["Local variables", "Global variables", "Registers"]
    );
    let [locals, globals] =
        [0, 1].map(|index| scopes[index]["variablesReference"].clone());
    assert_eq!(
        editor.list_variables(&locals)[..3],
        ["count=5 (0x05)", "is_ready=true", "letter='A' (65)"]
    );
    let mut unfold = |group: &Value, name: &str, range: Value| -> Vec<Value> {
        let arguments = json!({"variablesReference": group});
        let mut body = editor.request("variables", arguments);
        let list = body["variables"].as_array_mut().unwrap();
        let found = list.iter().find(|variable| variable["name"] == name);
        let found = found.unwrap_or_else(|| panic!("{name}: {list:?}"));
        let mut arguments = range;
        arguments["variablesReference"] = found["variablesReference"].clone();
        let body = editor.request("variables", arguments);
        body["variables"].as_array().unwrap().clone()
    };
    // A pointer shows the fields of its struct at once.
    let fields = unfold(&locals, "ball", json!({}));
    assert_eq!(fields[2]["name"], "next");
    assert_eq!(fields[2]["type"], "Ball*");
    assert_eq!(fields[2]["evaluateName"], "ball->next");
    let elements = unfold(&globals, "balls", json!({}));
    assert_eq!(elements.len(), 2);
    assert_eq!(elements[1]["evaluateName"], "balls[1]");
    assert_eq!(elements[1]["value"], "{ x = 0, speed = -5, next = 0x0000 }");
    // The editor asks for a long array in pieces.
    let range = json!({"filter": "indexed", "start": 200, "count": 100});
    let elements = unfold(&globals, "row", range);
    assert_eq!(elements.len(), 100);
    assert_eq!(elements[50]["name"], "[250]");
    assert_eq!(elements[50]["value"], "9 (0x09)");
    let text = unfold(&globals, "title", json!({}));
    assert_eq!(text[0]["evaluateName"], "*title");
    assert_eq!(text[0]["value"], "'H' (72)");

    for (scope, name, value, expected) in [
        (0, "count", "200", "200 (0xC8)"),
        (0, "count", "0x10", "16 (0x10)"),
        (0, "count", "256", "256 does not fit into a u8"),
        (0, "count", "-1", "-1 does not fit into a u8"),
        (0, "count", "many", "many is no value for a u8"),
        (0, "is_ready", "false", "false"),
        (0, "letter", "'z' (122)", "'z' (122)"),
        (0, "ball", "balls", ""),
        (1, "a", "3 (0x03)", "3 (0x03)"),
        (1, "balls", "3", "a Ball[2] cannot be changed as a whole"),
    ] {
        let shown = editor.change(0, scope, name, value);
        assert!(shown.starts_with(expected), "{name} = {value}: {shown}");
        assert!(!expected.is_empty() || shown.ends_with(" balls"), "{shown}");
    }
    editor.request("variables", json!({"variablesReference": locals}));

    // In the source, `a` is the variable.
    assert_eq!(editor.read_value("a", 0), "3 (0x03)");
    assert!(editor.read_value("$a", 0).starts_with("0x"));
    assert!(editor.read_value("hl", 0).starts_with("0x"));
    assert_eq!(editor.read_value("ball->next->speed", 0), "-5 (0xFFFB)");
    assert_eq!(
        editor.enter("set ball->next->speed -300"),
        "ball->next->speed = -300 (0xFED4)\n"
    );
    assert_eq!(editor.enter("print balls[1].speed"), "-300 (0xFED4)\n");
    assert!(editor.enter("set hl 1234").contains("HL 1234"));
    let mut hover = |text: &str| {
        let arguments =
            json!({"expression": text, "context": "hover", "frameId": 0});
        editor.ask("evaluate", arguments)
    };
    assert_eq!(hover("ball->next")["body"]["type"], "Ball*");
    // No register and no number: that would be misleading here.
    for text in ["b", "32", "round", "main"] {
        assert_eq!(hover(text)["success"], false, "{text}");
    }
    let machine = editor.quit();
    assert_eq!(machine.cpu.registers.get_hl(), 0x1234);
}

/// Verify calls through pointers: names, steps and variables of the caller.
#[test]
fn verify_compiled_pointers() {
    let program = compile_program("compiled_pointers", POINTER_SOURCE, false);
    let mut editor = Editor::connect();
    // The jumps are behind the last statement of `apply`, but a breakpoint
    // there does not stop at them.
    editor.start_program(&program, &[18, 21], false);
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[18, 24]));
    let stop = editor.go("stepIn");
    assert_eq!(skip_rom(stop), build_stop("step", &[5, 18, 24]));
    let text = editor.enter("calls");
    assert!(text.starts_with("> 0  8000 double  called from"), "{text}");
    let stop = editor.go("stepOut");
    assert_eq!(skip_rom(stop), build_stop("step", &[18, 24]));
    assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[19, 24]));

    editor.set_breakpoints(&program, &[9]);
    let stop = editor.go("continue");
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[9, 19, 24]));
    let frames = editor.list_frames();
    assert_eq!(frames[0]["name"], "mix");
    assert_eq!(frames[1]["name"], "apply");
    assert_eq!(editor.read_value("a", 0), "10 (0x000A)");
    assert_eq!(editor.read_value("count", 1), "10 (0x0A)");
    assert!(editor.read_value("change", 1).ends_with(" double"));
    assert!(editor.read_value("join", 1).ends_with(" mix"));
    // The variables follow a register that the user changes, in both ways.
    let pointer = editor.read_value("$ix", 0);
    let pointer = pointer.split(' ').next().unwrap();
    editor.change(0, 2, "IX", "0x8000");
    assert_ne!(editor.read_value("a", 0), "10 (0x000A)");
    editor.enter(&format!("set ix {pointer}"));
    assert_eq!(editor.read_value("a", 0), "10 (0x000A)");

    // A routine in assembly gets a value in IX.
    editor.set_breakpoints(&program, &[20]);
    let stop = editor.go("continue");
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[20, 24]));
    let stop = editor.go("stepIn");
    assert_eq!(skip_rom(stop), build_stop("step", &[13, 20, 24]));
    assert!(editor.read_value("$ix", 0).starts_with("0x1234"));
    assert_eq!(editor.read_value("count", 1), "10 (0x0A)");
    editor.quit();
}

/// Verify steps and breakpoints for functions that are inserted.
#[test]
fn verify_inserted_functions() {
    let program = compile_program("inserted", INSERTED_SOURCE, false);
    let mut editor = Editor::connect();
    editor.start_program(&program, &[19], false);
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[19]));
    for line in [20, 21, 22, 23] {
        assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[line]));
    }
    let stop = editor.go("continue");
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[19]));
    // The function is a frame, as if it was called.
    for lines in [
        &[15, 19][..],
        // The line still has to store the result.
        &[19],
        &[20],
        &[7, 20],
        &[21],
        &[12, 21],
    ] {
        assert_eq!(skip_rom(editor.go("stepIn")), build_stop("step", lines));
    }
    assert_eq!(editor.list_frames()[0]["name"], "inserted in main");
    assert_eq!(editor.list_frames()[1]["name"], "main");
    assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[21]));
    assert_eq!(skip_rom(editor.go("next")), build_stop("step", &[22]));

    // A line of the function is in each copy. This one is a loop, so it stops
    // in each of its rounds.
    editor.set_breakpoints(&program, &[7]);
    for lines in [[7, 22]; 4].iter().chain(&[[7, 20]; 3]) {
        let stop = editor.go("continue");
        assert_eq!(skip_rom(stop), build_stop("breakpoint", lines));
    }
    editor.quit();
}

/// Verify what an editor shows for the strings of a compiled program.
#[test]
fn verify_compiled_strings() {
    let program = compile_program("compiled_strings", STRING_SOURCE, false);
    let mut editor = Editor::connect();
    editor.start_program(&program, &[8], false);
    editor.wait_for_stop();
    let body = editor.request("scopes", json!({"frameId": 0}));
    let [locals, globals] =
        [0, 1].map(|index| body["scopes"][index]["variablesReference"].clone());
    let shown = editor.list_variables(&locals);
    assert_eq!(shown[0], "line=\"Aars\"");
    assert!(shown[1].starts_with("text=0x"), "{shown:?}");
    assert!(shown[1].ends_with(" \"Ada\""), "{shown:?}");
    assert_eq!(shown.len(), 2, "{shown:?}");
    let shown = editor.list_variables(&globals);
    assert_eq!(shown[..2], ["planet=\"Aars\"", "rows={ \"one\", \"two\" }"]);
    let arguments = json!({"variablesReference": locals});
    let body = editor.request("variables", arguments);
    let line = &body["variables"][0];
    assert_eq!(line["type"], "str[6]");
    assert_eq!(line["indexedVariables"], 6);
    assert_eq!(editor.read_value("line[1]", 0), "'a' (97)");

    // The editor sends the value that the user has edited.
    for (scope, name, value, expected) in [
        (0, "line", "\"a  b\"", "\"a  b\""),
        (1, "planet", "\"Venus\"", "\"Venus\""),
        (
            1,
            "planet",
            "\"Saturn\"",
            "\"Saturn\" needs 7 bytes with the 0 at its end, but a str[6] \
             has 6",
        ),
    ] {
        assert_eq!(editor.change(0, scope, name, value), expected);
    }
    // It is the same string.
    assert_eq!(editor.read_value("line", 0), "\"Venus\"");
    let shown = editor.enter("set line \"x  y\"");
    assert_eq!(shown, "line = \"x  y\"\n");
    assert_eq!(editor.read_value("planet", 0), "\"x  y\"");

    // The same function with a shorter string.
    editor.go("continue");
    let shown = editor.enter("variables");
    assert!(shown.starts_with("str[4] line = \"Awo\"\nconst str text = "));
    editor.quit();
}

/// Verify what stands under the mouse in an assembly source.
#[test]
fn verify_hovering() {
    let program = build_program("hovering");
    let mut editor = Editor::connect();
    editor.start_program(&program, &[8], false);
    editor.wait_for_stop();
    let mut hover = |text: &str| {
        let arguments =
            json!({"expression": text, "context": "hover", "frameId": 0});
        let mut reply = editor.ask("evaluate", arguments);
        reply["body"]["result"].take()
    };
    assert_eq!(hover("HL"), "0x1234 (4660)");
    assert_eq!(hover("work"), "0x800C (32780)");
    // `DEC` is an instruction, although it could be a hexadecimal number.
    for text in ["DEC", "10", "CALL"] {
        assert_eq!(hover(text), Value::Null, "{text}");
    }
    editor.quit();
}

/// Verify breakpoints that the user has typed instead of clicking at a line.
#[test]
fn verify_typed_breakpoints() {
    let program = build_program("typed");
    let mut editor = Editor::connect();
    editor.start_program(&program, &[], true);
    editor.wait_for_stop();
    let texts = ["work", "test.asm:8 if 9000 == 05", "nowhere", "$hl", ""];
    let states = editor.type_breakpoints(&texts);
    assert_eq!(states[0]["verified"], true);
    assert_eq!(states[0]["line"], Value::Null);
    assert_eq!(states[1]["verified"], true);
    for (index, reason) in [(2, "nowhere"), (3, "register"), (4, "no text")] {
        assert_eq!(states[index]["verified"], false);
        let message = states[index]["message"].as_str().unwrap();
        assert!(message.contains(reason), "{message}");
    }
    // The condition is not met, so the machine passes line 8.
    let stop = editor.go("continue");
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[15, 8]));

    // Without a condition, a line at the same address always stops. It gives
    // the place back when it goes.
    let list = "break\n";
    let has_condition = |editor: &mut Editor| editor.enter(list).contains("if");
    assert!(has_condition(&mut editor));
    editor.set_breakpoints(&program, &[8]);
    assert!(!has_condition(&mut editor));
    editor.set_breakpoints(&program, &[]);
    assert!(has_condition(&mut editor));
    // There can be only one condition for each address.
    let states =
        editor.type_breakpoints(&["main if 9000 == 1", "main if 9000 == 2"]);
    assert_eq!(states[0]["verified"], true);
    assert_eq!(states[1]["verified"], false);
    // One without a condition always counts, also as the second one.
    editor.type_breakpoints(&["main if 9000 == 1", "main"]);
    assert!(!has_condition(&mut editor));
    // One of the console stays as it is.
    editor.enter("break wait if 9000 == 3");
    editor.type_breakpoints(&["wait"]);
    editor.type_breakpoints(&[]);
    let shown = editor.enter(list);
    assert!(shown.contains("wait:") && shown.contains("if 9000 == 03"));
    assert!(!shown.contains("main:"), "{shown}");
    // Without banks, there is nothing to tell about the memory.
    let body = editor.request("scopes", json!({"frameId": 0}));
    assert!(!body.to_string().contains("Visible memory"));
    editor.quit();
}

/// Verify that a typed name is found when its program is loaded.
#[test]
fn verify_later_name() {
    let program = build_program("later");
    let mut editor = Editor::connect();
    editor.request("initialize", json!({"adapterID": "zedex"}));
    editor.request("launch", json!({"stopOnEntry": true}));
    let states = editor.type_breakpoints(&["work"]);
    assert_eq!(states[0]["verified"], false);
    editor.request("configurationDone", json!({}));
    editor.wait_for_stop();
    editor.enter(&format!("tape run {}", program.tape.display()));
    let event = editor.wait_for("breakpoint");
    assert_eq!(event["breakpoint"]["id"], states[0]["id"]);
    assert_eq!(event["breakpoint"]["verified"], true);
    let stop = editor.wait_for_stop();
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[15, 8]));
    editor.quit();
}

/// Verify addresses in banks and the list of visible memories on the 128.
#[test]
fn verify_banks() {
    let program = assemble_program("banks", BANK_SOURCE);
    let mut editor = Editor::connect_to(SPECTRUM_128, &["128-0", "128-1"]);
    editor.start_program(&program, &[8], true);
    editor.wait_for_stop();
    editor.enter("poke 3@0123 C9\npoke 4@0123 C9");
    let stop = editor.go("continue");
    assert_eq!(skip_rom(stop), build_stop("breakpoint", &[8]));
    editor.set_breakpoints(&program, &[]);
    let states = editor.type_breakpoints(&["0:4123", "9:C123", "4:C123"]);
    for (index, is_set) in [false, false, true].into_iter().enumerate() {
        assert_eq!(states[index]["verified"], is_set);
    }
    let (reason, lines) = editor.go("continue");
    assert_eq!((reason.as_str(), &lines[..2]), ("breakpoint", &[0, 9][..]));
    let frames = editor.list_frames();
    assert_eq!(frames[0]["name"], "4:C123");
    let visible = ["0000=rom1", "4000=5", "8000=2", "C000=4"];
    assert_eq!(editor.list_memories(&frames[0]), visible);

    // Each kind of address stops where it should.
    for (text, name) in [
        ("3@0123", "3:C123"),
        ("C123", "4:C123"),
        ("C123 if 3:C000", "3:C123"),
        ("C123 if 3@0000 == 0", "4:C123"),
        ("3:C123", "3:C123"),
    ] {
        editor.type_breakpoints(&[text]);
        editor.go("continue");
        assert_eq!(editor.list_frames()[0]["name"], name, "{text}");
    }

    // A caller has seen another bank than the routine sees now.
    editor.enter("set paging.bank 6");
    let frames = editor.list_frames();
    let banks = [0, 1].map(|frame| {
        let memories = editor.list_memories(&frames[frame]);
        memories.last().unwrap().clone()
    });
    assert_eq!(banks, ["C000=6", "C000=3"]);
    let reason = editor.change(0, 2, "C000", "4");
    assert!(reason.contains("a device chooses"), "{reason}");
    editor.quit();
}
