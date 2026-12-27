/// An XML-RPC value. Structs keep their order, which makes output stable.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i32),
    Bool(bool),
    Double(f64),
    Str(String),
    Base64(Vec<u8>),
    Array(Vec<Value>),
    Struct(Vec<(String, Value)>),
}

static EMPTY: Value = Value::Array(Vec::new());

impl Value {
    /// A struct member, or an empty value when it is missing.
    pub fn get(&self, key: &str) -> &Value {
        match self {
            Value::Struct(m) => m.iter().find(|(k, _)| k == key).map_or(&EMPTY, |(_, v)| v),
            _ => &EMPTY,
        }
    }

    /// An array item, or an empty value when it is missing.
    pub fn at(&self, index: usize) -> &Value {
        self.items().get(index).unwrap_or(&EMPTY)
    }

    pub fn has(&self, key: &str) -> bool {
        matches!(self, Value::Struct(m) if m.iter().any(|(k, _)| k == key))
    }

    pub fn items(&self) -> &[Value] {
        match self {
            Value::Array(v) => v,
            _ => &[],
        }
    }

    pub fn str(&self) -> &str {
        match self {
            Value::Str(s) => s,
            _ => "",
        }
    }

    pub fn int(&self) -> i64 {
        match self {
            Value::Int(i) => i64::from(*i),
            Value::Bool(b) => i64::from(*b),
            Value::Double(d) => *d as i64,
            Value::Str(s) => s.trim().parse().unwrap_or(0),
            _ => 0,
        }
    }

    pub fn bool(&self) -> bool {
        match self {
            Value::Str(s) => s == "1" || s.eq_ignore_ascii_case("true"),
            other => other.int() != 0,
        }
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Str(v.to_owned())
    }
}
impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::Str(v)
    }
}
impl From<i32> for Value {
    fn from(v: i32) -> Self {
        Value::Int(v)
    }
}
impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}
impl From<Vec<Value>> for Value {
    fn from(v: Vec<Value>) -> Self {
        Value::Array(v)
    }
}
