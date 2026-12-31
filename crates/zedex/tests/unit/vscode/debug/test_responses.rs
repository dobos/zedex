//! Tests of the module `response`.

use super::*;

/// Verify the messages that VS Code depends on.
#[test]
fn verify_responses() {
    let message = Reply::Done.build_message(5, "next");
    assert_eq!(message["request_seq"], 5);
    assert_eq!(message["command"], "next");
    assert_eq!(message["success"], true);

    let message = Reply::Failed("no {x}".into()).build_message(6, "a");
    assert_eq!(message["success"], false);
    assert_eq!(message["message"], "no {x}");
    assert_eq!(message["body"]["error"]["format"], "no |x|");

    assert_eq!(message["body"]["error"]["showUser"], true);
    let message = Reply::Failed("x".into()).build_message(6, "evaluate");
    assert_eq!(message["body"]["error"]["showUser"], false);

    let frame = |place| SourceFrame {
        number: 3,
        name: "main".to_string(),
        place,
    };
    let reply = Reply::Frames {
        frames: vec![frame(Some(("/a/b.asm".into(), 9))), frame(None)],
        total: 12,
    };
    let message = reply.build_message(1, "stackTrace");
    let frames = &message["body"]["stackFrames"];
    assert_eq!(message["body"]["totalFrames"], 12);
    assert_eq!(frames[0]["source"]["name"], "b.asm");
    assert_eq!(frames[0]["source"]["path"], "/a/b.asm");
    assert_eq!(frames[0]["line"], 9);
    assert_eq!(frames[1]["presentationHint"], "subtle");
    assert!(frames[1].get("source").is_none());

    let event = Event::Stopped {
        cause: StopCause::Breakpoint,
        text: None,
    };
    let message = event.build_message();
    assert_eq!(message["event"], "stopped");
    assert_eq!(message["body"]["reason"], "breakpoint");
    assert_eq!(message["body"]["threadId"], 1);
}

/// Verify that an editor learns what it can do with a variable.
#[test]
fn verify_variables() {
    let variable = Variable {
        name: "row".to_string(),
        value: "{ 1, 2 }".to_string(),
        parts: Some(4),
        elements: Some(2),
        kind: Some("u8[2]".to_string()),
        expression: Some("row".to_string()),
    };
    let reply = Reply::Variables(vec![variable.clone()]);
    let message = reply.build_message(1, "variables");
    let expected = json!({
        "name": "row", "value": "{ 1, 2 }", "variablesReference": 4,
        "indexedVariables": 2, "type": "u8[2]", "evaluateName": "row",
    });
    assert_eq!(message["body"]["variables"][0], expected);
    let message = Reply::Value(variable).build_message(1, "evaluate");
    assert_eq!(message["body"]["result"], "{ 1, 2 }");

    // What is not known is left out.
    let message = Reply::Value(Variable::default()).build_message(1, "x");
    let expected = json!({"result": "", "variablesReference": 0});
    assert_eq!(message["body"], expected);
}
