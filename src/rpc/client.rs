//! Asynchronous GBXRemote 2 connection.
//!
//! One task reads, one task writes. Calls are written in the order they are
//! queued, and nothing waits for an answer unless the caller asks for it.

use super::{Call, Value, xml};
use crate::log::{SLOW_CALL, took};
use anyhow::{Context, Result, bail};
use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpStream, tcp::OwnedReadHalf},
    sync::{mpsc, oneshot},
    time::timeout,
};

const PROTOCOL: &[u8] = b"GBXRemote 2";
/// The dedicated server drops requests above 512 KiB, headers included.
pub const MAX_REQUEST: usize = 512 * 1024 - 8;
const MAX_RESPONSE: usize = 8 * 1024 * 1024;
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq)]
pub struct Callback {
    pub method: String,
    pub params: Vec<Value>,
    pub received: Instant,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RpcError {
    /// The server answered with an error.
    Fault {
        code: i64,
        message: String,
    },
    TooLarge(usize),
    Disconnected,
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RpcError::Fault { code, message } => write!(f, "{message} ({code})"),
            RpcError::TooLarge(n) => write!(f, "request too large ({n} bytes)"),
            RpcError::Disconnected => f.write_str("connection to the game server lost"),
        }
    }
}
impl std::error::Error for RpcError {}

type Reply = Result<Value, RpcError>;
type Pending = Arc<Mutex<HashMap<u32, oneshot::Sender<Reply>>>>;

#[derive(Clone)]
pub struct Client {
    outgoing: mpsc::UnboundedSender<(String, oneshot::Sender<Reply>)>,
}

impl Client {
    /// Connects and checks the protocol. Callbacks arrive on the returned
    /// channel, which closes when the connection is lost.
    pub async fn connect(address: &str) -> Result<(Self, mpsc::UnboundedReceiver<Callback>)> {
        let stream = timeout(Duration::from_secs(10), TcpStream::connect(address))
            .await
            .context("the game server did not answer in time")??;
        stream.set_nodelay(true)?;
        let (read, mut write) = stream.into_split();
        let mut read = BufReader::with_capacity(64 * 1024, read);

        let size = read.read_u32_le().await? as usize;
        if size > 64 {
            bail!("unexpected greeting: this is not a GBXRemote port");
        }
        let mut greeting = vec![0; size];
        read.read_exact(&mut greeting).await?;
        if greeting != PROTOCOL {
            bail!("unsupported protocol {:?}", String::from_utf8_lossy(&greeting));
        }

        let pending: Pending = Arc::default();
        let (outgoing, mut queue) = mpsc::unbounded_channel::<(String, oneshot::Sender<Reply>)>();
        let (callbacks, incoming) = mpsc::unbounded_channel();

        let waiting = pending.clone();
        let writer = tokio::spawn(async move {
            let mut handle: u32 = 0x8000_0000;
            while let Some((xml, reply)) = queue.recv().await {
                handle = handle.wrapping_add(1) | 0x8000_0000;
                waiting.lock().unwrap().insert(handle, reply);
                let mut packet = Vec::with_capacity(xml.len() + 8);
                packet.extend_from_slice(&(xml.len() as u32).to_le_bytes());
                packet.extend_from_slice(&handle.to_le_bytes());
                packet.extend_from_slice(xml.as_bytes());
                if write.write_all(&packet).await.is_err() {
                    break;
                }
            }
        });
        tokio::spawn(async move {
            if let Err(e) = read_loop(&mut read, &pending, &callbacks).await {
                tracing::debug!("game connection closed: {e:#}");
            }
            // Stopping the writer closes the queue, so later calls fail at once.
            writer.abort();
            pending.lock().unwrap().clear();
        });
        Ok((Self { outgoing }, incoming))
    }

    /// Queues a call right away. The answer can be awaited or dropped.
    pub fn send(&self, call: &Call) -> oneshot::Receiver<Reply> {
        let (tx, rx) = oneshot::channel();
        let xml = xml::encode_call(call);
        if xml.len() > MAX_REQUEST {
            let _ = tx.send(Err(RpcError::TooLarge(xml.len())));
        } else {
            // When the connection is gone the sender is dropped, which the receiver sees.
            let _ = self.outgoing.send((xml, tx));
        }
        rx
    }

    pub async fn call(&self, method: &str, params: impl Into<Vec<Value>>) -> Reply {
        let start = Instant::now();
        let reply = timeout(CALL_TIMEOUT, self.send(&Call::new(method, params))).await;
        took(method, start, SLOW_CALL);
        match reply {
            Ok(Ok(reply)) => reply,
            Ok(Err(_)) => Err(RpcError::Disconnected),
            Err(_) => {
                tracing::warn!("no answer to {method}");
                Err(RpcError::Disconnected)
            }
        }
    }

    /// Runs several calls in one round trip. Each has its own result.
    pub async fn multicall(&self, calls: Vec<Call>) -> Result<Vec<Reply>, RpcError> {
        let list = calls.into_iter().map(Call::into_value).collect::<Vec<_>>();
        let reply = self.call("system.multicall", vec![Value::Array(list)]).await?;
        Ok(split_multicall(&reply))
    }
}

/// Each multicall item is a one-value array, or a fault struct.
pub fn split_multicall(reply: &Value) -> Vec<Reply> {
    reply
        .items()
        .iter()
        .map(|item| {
            if item.has("faultCode") {
                Err(RpcError::Fault {
                    code: item.get("faultCode").int(),
                    message: item.get("faultString").str().to_owned(),
                })
            } else {
                Ok(item.at(0).clone())
            }
        })
        .collect()
}

async fn read_loop(
    read: &mut BufReader<OwnedReadHalf>,
    pending: &Pending,
    callbacks: &mpsc::UnboundedSender<Callback>,
) -> Result<()> {
    loop {
        let size = read.read_u32_le().await? as usize;
        let handle = read.read_u32_le().await?;
        if size > MAX_RESPONSE {
            bail!("oversized packet ({size} bytes)");
        }
        let mut body = vec![0; size];
        read.read_exact(&mut body).await?;
        let message = xml::decode(&body);
        if handle & 0x8000_0000 == 0 {
            match message {
                Ok(xml::Message::Call(Call { method, params })) => {
                    if callbacks.send(Callback { method, params, received: Instant::now() }).is_err() {
                        return Ok(());
                    }
                }
                // Not its content, which may be private.
                Err(e) => tracing::warn!("ignored a callback that could not be read: {e:#}"),
                Ok(_) => tracing::warn!("ignored a callback that is not a call"),
            }
        } else if let Some(reply) = pending.lock().unwrap().remove(&handle) {
            let _ = reply.send(match message {
                Ok(xml::Message::Response(mut v)) if !v.is_empty() => Ok(v.swap_remove(0)),
                Ok(xml::Message::Response(_)) => Ok(Value::Array(Vec::new())),
                Ok(xml::Message::Fault { code, message }) => Err(RpcError::Fault { code, message }),
                Ok(xml::Message::Call(_)) => Err(RpcError::Fault { code: 0, message: "unexpected answer".into() }),
                Err(e) => Err(RpcError::Fault { code: 0, message: format!("unreadable answer: {e:#}") }),
            });
        }
    }
}
