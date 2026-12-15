//! Lightspeed server programs.
//!
//! The server answers with a small program for the client's database: a
//! JSON tree of steps (`[1, …]` a block, `[5, "name", args…]` a stored
//! procedure call, `[23, cond, then, else]` an if, `[19, "123"]` a 64-bit
//! integer, `[9]` undefined; see the web client's `LSDatascriptJSONEval`).
//! This client keeps no database: it collects the stored procedure calls,
//! each with its literal arguments, and turns the ones it knows into events.

use serde_json::Value as Json;

/// A literal argument of a stored procedure call.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<Value>),
    /// An expression this client does not evaluate (a variable, a call).
    Unknown,
}

/// One stored procedure call.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub name: String,
    pub args: Vec<Value>,
}

/// The calls in a program, in order, wherever they are in its blocks and
/// branches. Conditions are not evaluated: the server guards inserts with
/// checks against the client's own database, which this client has not.
pub fn calls(program: &Json) -> Vec<Call> {
    let mut out = Vec::new();
    walk(program, &mut out);
    out
}

/// Parses a program's text (`{"name":null,"step":[…]}`).
pub fn parse(text: &str) -> Result<Vec<Call>, crate::Error> {
    #[derive(serde::Deserialize)]
    struct Program {
        step: Json,
    }
    let program: Program = serde_json::from_str(text)
        .map_err(|e| crate::Error::Protocol(format!("lightspeed program: {e}")))?;
    Ok(calls(&program.step))
}

fn walk(step: &Json, out: &mut Vec<Call>) {
    let Json::Array(items) = step else {
        return;
    };
    if let (Some(Json::Number(op)), Some(Json::String(name))) = (items.first(), items.get(1)) {
        if op.as_u64() == Some(5) {
            out.push(Call {
                name: name.clone(),
                args: items[2..].iter().map(literal).collect(),
            });
        }
    }
    for item in items.iter().skip(1) {
        walk(item, out);
    }
}

fn literal(value: &Json) -> Value {
    match value {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => n
            .as_i64()
            .map(Value::Int)
            .or_else(|| n.as_f64().map(Value::Float))
            .unwrap_or(Value::Unknown),
        Json::String(s) => Value::Str(s.clone()),
        Json::Array(items) => match items.first().and_then(Json::as_u64) {
            Some(19) => items
                .get(1)
                .and_then(Json::as_str)
                .and_then(|s| s.parse().ok())
                .map(Value::Int)
                .unwrap_or(Value::Unknown),
            Some(9) => Value::Null,
            Some(10) => Value::Float(f64::INFINITY),
            Some(11) => Value::Float(f64::NAN),
            Some(8) => Value::List(items[1..].iter().map(literal).collect()),
            _ => Value::Unknown,
        },
        Json::Object(_) => Value::Unknown,
    }
}

/// Typed access to a call's arguments by position.
pub struct Args<'a>(pub &'a [Value]);

impl Args<'_> {
    pub fn i64(&self, index: usize) -> Option<i64> {
        match self.0.get(index)? {
            Value::Int(n) => Some(*n),
            Value::Float(f) if f.is_finite() => Some(*f as i64),
            Value::Str(s) => s.parse().ok(),
            _ => None,
        }
    }

    pub fn str(&self, index: usize) -> Option<String> {
        match self.0.get(index)? {
            Value::Str(s) => Some(s.clone()),
            Value::Int(n) => Some(n.to_string()),
            _ => None,
        }
    }

    /// A string that is present and not empty.
    pub fn text(&self, index: usize) -> Option<String> {
        self.str(index).filter(|s| !s.is_empty())
    }

    pub fn bool(&self, index: usize) -> bool {
        match self.0.get(index) {
            Some(Value::Bool(b)) => *b,
            Some(Value::Int(n)) => *n != 0,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_calls_from_blocks_and_branches() {
        let text = r#"{"name":null,"step":[1,[4,0,1,[5,"taskExists",[19,"47"]]],[23,[2,0],[1,[5,"removeTask",[19,"47"],[9]]]],[5,"upsertMessage","hi",[9],[19,"80"],[19,"-12"],true,1.5,[8,[19,"1"],"a"]]]}"#;
        let calls = parse(text).unwrap();
        assert_eq!(
            calls.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["taskExists", "removeTask", "upsertMessage"]
        );
        assert_eq!(
            calls[2].args,
            vec![
                Value::Str("hi".into()),
                Value::Null,
                Value::Int(80),
                Value::Int(-12),
                Value::Bool(true),
                Value::Float(1.5),
                Value::List(vec![Value::Int(1), Value::Str("a".into())]),
            ]
        );
        let args = Args(&calls[2].args);
        assert_eq!(args.i64(3), Some(-12));
        assert_eq!(args.text(0).as_deref(), Some("hi"));
        assert!(args.bool(4));
        assert_eq!(args.i64(1), None);
    }
}
