//! Tests of the module `requests`.

use super::*;
use serde_json::json;

/// Verify the arguments of requests as VS Code sends them.
#[test]
fn verify_requests() {
    let parse = |name: &str, arguments: Value| {
        let message = json!({
            "seq": 7, "type": "request", "command": name,
            "arguments": arguments
        });
        let request = Request::from_message(&message).unwrap();
        assert_eq!((request.number, request.name.as_str()), (7, name));
        request.action
    };
    assert_eq!(
        parse("launch", json!({"program": "a.tap", "stopOnEntry": true})),
        Ok(Action::Launch {
            program: Some("a.tap".to_string()),
            is_stopping: true
        })
    );
    let arguments = json!({
        "source": {"path": "/a.asm"},
        "breakpoints": [{"line": 3}, {"line": 9, "column": 2}]
    });
    assert_eq!(
        parse("setBreakpoints", arguments),
        Ok(Action::SetBreakpoints {
            path: "/a.asm".to_string(),
            lines: vec![3, 9]
        })
    );
    let arguments = json!({"breakpoints": [{"name": "3:C123"}]});
    assert_eq!(
        parse("setFunctionBreakpoints", arguments),
        Ok(Action::SetTypedBreakpoints {
            texts: vec!["3:C123".to_string()]
        })
    );
    assert_eq!(
        parse("stackTrace", json!({"threadId": 1, "levels": 0})),
        Ok(Action::ListFrames {
            start: 0,
            count: None
        })
    );
    assert_eq!(
        parse("disconnect", Value::Null),
        Ok(Action::Disconnect { is_ending: None })
    );
    let text = "a\n\u{1F600} symbols";
    let place = json!({"text": text, "line": 2, "column": 6});
    assert_eq!(
        parse("completions", place),
        Ok(Action::Complete {
            text: "\u{1F600} sy".to_string()
        })
    );
    let command = json!({"expression": "calls", "context": "repl"});
    assert_eq!(
        parse("evaluate", command),
        Ok(Action::RunCommand {
            text: "calls".to_string(),
            frame: None
        })
    );
    let watch = json!({"expression": "hl", "context": "watch", "frameId": 2});
    assert_eq!(
        parse("evaluate", watch),
        Ok(Action::Evaluate {
            text: "hl".to_string(),
            frame: Some(2),
            is_hovered: false
        })
    );
    let parts = json!({"variablesReference": 3, "start": 100, "count": 50});
    assert_eq!(
        parse("variables", parts),
        Ok(Action::ListVariables {
            group: 3,
            start: 100,
            count: Some(50)
        })
    );
    assert!(parse("setVariable", json!({"name": "HL"})).is_err());
    assert!(parse("scopes", json!({"frameId": -1})).is_err());
    assert!(parse("setBreakpoints", json!({})).is_err());
    assert!(parse("unknown", json!({})).is_err());
    let reply = json!({"seq": 1, "type": "response"});
    assert_eq!(Request::from_message(&reply), None);
}
