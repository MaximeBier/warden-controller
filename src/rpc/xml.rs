//! XML-RPC encoding and decoding.

use super::{Call, Value};
use anyhow::{Context, Result, bail};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use quick_xml::{Reader, events::Event};
use std::fmt::Write;

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>";

/// Longer codes, like emojis: the game refuses the whole call that holds one.
pub const LAST: char = '\u{fffd}';

/// Escapes text for XML and drops what XML or the game cannot carry.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || c > LAST => {}
            c => out.push(c),
        }
    }
    out
}

fn write_value(out: &mut String, v: &Value) {
    out.push_str("<value>");
    let _ = match v {
        Value::Int(i) => write!(out, "<int>{i}</int>"),
        Value::Bool(b) => write!(out, "<boolean>{}</boolean>", u8::from(*b)),
        Value::Double(d) => write!(out, "<double>{d}</double>"),
        Value::Str(s) => write!(out, "<string>{}</string>", escape(s)),
        Value::Base64(b) => write!(out, "<base64>{}</base64>", B64.encode(b)),
        Value::Array(items) => {
            out.push_str("<array><data>");
            items.iter().for_each(|i| write_value(out, i));
            out.push_str("</data></array>");
            Ok(())
        }
        Value::Struct(members) => {
            out.push_str("<struct>");
            for (name, value) in members {
                let _ = write!(out, "<member><name>{}</name>", escape(name));
                write_value(out, value);
                out.push_str("</member>");
            }
            out.push_str("</struct>");
            Ok(())
        }
    };
    out.push_str("</value>");
}

fn write_params(out: &mut String, params: &[Value]) {
    out.push_str("<params>");
    for p in params {
        out.push_str("<param>");
        write_value(out, p);
        out.push_str("</param>");
    }
    out.push_str("</params>");
}

pub fn encode_call(call: &Call) -> String {
    let mut out = format!("{HEADER}<methodCall><methodName>{}</methodName>", escape(&call.method));
    write_params(&mut out, &call.params);
    out.push_str("</methodCall>");
    out
}

pub fn encode_response(value: &Value) -> String {
    let mut out = format!("{HEADER}<methodResponse>");
    write_params(&mut out, std::slice::from_ref(value));
    out.push_str("</methodResponse>");
    out
}

pub fn encode_fault(code: i32, message: &str) -> String {
    let mut out = format!("{HEADER}<methodResponse><fault>");
    write_value(&mut out, &fault(code, message));
    out.push_str("</fault></methodResponse>");
    out
}

pub fn fault(code: i32, message: &str) -> Value {
    Value::Struct(vec![("faultCode".into(), code.into()), ("faultString".into(), message.into())])
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Call(Call),
    Response(Vec<Value>),
    Fault { code: i64, message: String },
}

/// Containers being read, innermost last.
enum Frame {
    Value { text: String, done: Option<Value> },
    Array(Vec<Value>),
    Struct { members: Vec<(String, Value)>, name: String },
}

pub fn decode(bytes: &[u8]) -> Result<Message> {
    // Nicknames may hold broken UTF-8. A damaged character must not lose the message.
    let text = String::from_utf8_lossy(bytes);
    let mut reader = Reader::from_str(&text);
    reader.config_mut().check_end_names = false;

    let mut stack: Vec<Frame> = Vec::new();
    let mut top: Vec<Value> = Vec::new();
    let mut tag = String::new();
    let mut method = None;
    let mut is_fault = false;
    let mut root_seen = false;

    loop {
        match reader.read_event().context("invalid XML")? {
            Event::Eof => break,
            Event::Start(e) => {
                tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                match tag.as_str() {
                    "methodCall" | "methodResponse" => root_seen = true,
                    "fault" => is_fault = true,
                    "value" => stack.push(Frame::Value { text: String::new(), done: None }),
                    "array" => stack.push(Frame::Array(Vec::new())),
                    "struct" => stack.push(Frame::Struct { members: Vec::new(), name: String::new() }),
                    "string" | "int" | "i4" | "boolean" | "double" | "base64" => {
                        if let Some(Frame::Value { text, .. }) = stack.last_mut() {
                            text.clear();
                        }
                    }
                    _ => {}
                }
            }
            Event::Empty(e) => match e.name().as_ref() {
                b"value" | b"string" => put(&mut stack, &mut top, Value::Str(String::new()), e.name().as_ref()),
                b"array" => put(&mut stack, &mut top, Value::Array(Vec::new()), b"array"),
                b"struct" => put(&mut stack, &mut top, Value::Struct(Vec::new()), b"struct"),
                _ => {}
            },
            Event::Text(e) => {
                let raw = String::from_utf8_lossy(&e).into_owned();
                let s = quick_xml::escape::unescape(&raw).map(|c| c.into_owned()).unwrap_or(raw);
                push_text(&mut stack, &tag, &mut method, &s);
            }
            Event::CData(e) => push_text(&mut stack, &tag, &mut method, &String::from_utf8_lossy(&e)),
            Event::End(e) => {
                let name = e.name();
                match name.as_ref() {
                    b"string" | b"int" | b"i4" | b"boolean" | b"double" | b"base64" => {
                        if let Some(Frame::Value { text, done }) = stack.last_mut() {
                            *done = Some(scalar(name.as_ref(), text));
                        }
                    }
                    b"array" | b"struct" => {
                        let value = match stack.pop() {
                            Some(Frame::Array(v)) => Value::Array(v),
                            Some(Frame::Struct { members, .. }) => Value::Struct(members),
                            _ => bail!("unbalanced XML-RPC containers"),
                        };
                        if let Some(Frame::Value { done, .. }) = stack.last_mut() {
                            *done = Some(value);
                        }
                    }
                    b"value" => {
                        let Some(Frame::Value { text, done }) = stack.pop() else {
                            bail!("unbalanced XML-RPC value");
                        };
                        put(&mut stack, &mut top, done.unwrap_or(Value::Str(text)), b"value");
                    }
                    _ => {}
                }
                tag.clear();
            }
            _ => {}
        }
    }
    if !root_seen || !stack.is_empty() {
        bail!("incomplete XML-RPC message");
    }
    Ok(match method {
        Some(method) => Message::Call(Call { method, params: top }),
        None if is_fault => {
            let f = top.first().context("empty fault")?;
            Message::Fault { code: f.get("faultCode").int(), message: f.get("faultString").str().to_owned() }
        }
        None => Message::Response(top),
    })
}

fn push_text(stack: &mut [Frame], tag: &str, method: &mut Option<String>, s: &str) {
    match (tag, stack.last_mut()) {
        ("methodName", _) => method.get_or_insert_with(String::new).push_str(s),
        ("name", Some(Frame::Struct { name, .. })) => name.push_str(s),
        (_, Some(Frame::Value { text, .. })) => text.push_str(s),
        _ => {}
    }
}

/// Stores a finished value in the container that holds it.
fn put(stack: &mut [Frame], top: &mut Vec<Value>, value: Value, tag: &[u8]) {
    match stack.last_mut() {
        None => top.push(value),
        Some(Frame::Array(items)) => items.push(value),
        Some(Frame::Struct { members, name }) => members.push((std::mem::take(name), value)),
        Some(Frame::Value { done, .. }) if tag != b"value" => *done = Some(value),
        Some(Frame::Value { .. }) => {}
    }
}

fn scalar(tag: &[u8], text: &str) -> Value {
    let t = text.trim();
    match tag {
        b"int" | b"i4" => Value::Int(t.parse::<i64>().unwrap_or(0) as i32),
        b"boolean" => Value::Bool(t == "1" || t == "true"),
        b"double" => Value::Double(t.parse().unwrap_or(0.0)),
        b"base64" => {
            let clean: String = t.split_whitespace().collect();
            Value::Base64(B64.decode(clean).unwrap_or_default())
        }
        _ => Value::Str(text.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_game_refuses_is_dropped() {
        assert_eq!(escape("a\u{1f600}b\u{1}\u{ffff}★"), "ab★");
    }

    #[test]
    fn values_survive_a_round_trip() {
        let v = Value::Struct(vec![
            ("Name".into(), "$f00Ünïcode & <tags>\n\"q\"".into()),
            ("Empty".into(), "".into()),
            ("Time".into(), (-1).into()),
            ("On".into(), true.into()),
            ("Pos".into(), Value::Double(1.5)),
            ("Raw".into(), Value::Base64(vec![0, 255, 10])),
            ("List".into(), Value::Array(vec![1.into(), "a".into(), Value::Array(vec![]), Value::Struct(vec![])])),
        ]);
        let call = Call::new("Do.It", vec![v.clone()]);
        assert_eq!(decode(encode_call(&call).as_bytes()).unwrap(), Message::Call(call));
        assert_eq!(decode(encode_response(&v).as_bytes()).unwrap(), Message::Response(vec![v]));
    }

    #[test]
    fn untyped_values_are_strings_and_whitespace_is_ignored() {
        let xml = "<?xml version=\"1.0\"?>\n<methodResponse>\n <params>\n  <param>\n   <value>hello there</value>\n  </param>\n  <param><value>\n<array>\n<data>\n</data></array></value></param><param><value/></param></params></methodResponse>";
        assert_eq!(
            decode(xml.as_bytes()).unwrap(),
            Message::Response(vec!["hello there".into(), Value::Array(vec![]), "".into()])
        );
    }

    #[test]
    fn faults_and_damaged_text_are_read() {
        assert_eq!(
            decode(encode_fault(-1000, "Login unknown.").as_bytes()).unwrap(),
            Message::Fault { code: -1000, message: "Login unknown.".into() }
        );
        let mut xml = b"<methodCall><methodName>X</methodName><params><param><value><string>a".to_vec();
        xml.push(0xff);
        xml.extend_from_slice(b"b</string></value></param></params></methodCall>");
        let Message::Call(call) = decode(&xml).unwrap() else { panic!() };
        assert_eq!(call.params[0].str(), "a\u{fffd}b");
        assert!(decode(b"<methodResponse><params><param><value>").is_err());
    }
}
