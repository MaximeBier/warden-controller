//! XML-RPC and the GBXRemote 2 transport spoken by the dedicated server.

pub mod client;
pub mod value;
pub mod xml;

pub use client::{Callback, Client, RpcError};
pub use value::Value;

/// One remote call: a method name and its parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub method: String,
    pub params: Vec<Value>,
}

impl Call {
    pub fn new(method: &str, params: impl Into<Vec<Value>>) -> Self {
        Self { method: method.to_owned(), params: params.into() }
    }

    /// The struct form used inside `system.multicall`.
    pub fn into_value(self) -> Value {
        Value::Struct(vec![("methodName".into(), self.method.into()), ("params".into(), Value::Array(self.params))])
    }
}
