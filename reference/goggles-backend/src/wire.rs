//! The stdio line protocol: one request per line in, one envelope per line out.
//! Executions run concurrently, replies are written serially in arrival order, and an
//! envelope is serialized in full before the first byte is written.
//! Nothing but envelopes may reach stdout, and a write failure may not abandon work:
//! the reader is aborted and every accepted task is drained to completion first.
use std::io;
use std::sync::Arc;

use serde::Serialize;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};

use crate::{
    dispatch::Backend,
    error::{ErrorCode, WireError},
    protocol::{Envelope, Request},
    tool::Tool,
};

/// Serialize completely before writing so a failure can never emit half an envelope.
pub fn encode_response<T: Serialize>(response: &Envelope<T>) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(response).unwrap_or_else(|_| {
        // Fixed bytes keep the serialization-failure path independent of the serializer.
        br#"{"ok":false,"error":{"code":"E_BAD_ENVELOPE","msg":"Could not serialize response","raw":"","output":[]}}"#.to_vec()
    });
    bytes.push(b'\n');
    bytes
}

pub async fn serve<T: Tool>(
    mut input: impl AsyncBufRead + Unpin + Send + 'static,
    mut output: impl AsyncWrite + Unpin,
    backend: Arc<Backend<T>>,
) -> io::Result<()> {
    let (sender, mut receiver) =
        tokio::sync::mpsc::channel::<tokio::task::JoinHandle<Envelope<serde_json::Value>>>(32);
    let reader = tokio::spawn(async move {
        let mut line = Vec::new();
        loop {
            line.clear();
            match input.read_until(b'\n', &mut line).await {
                Ok(0) => return Ok(()),
                Ok(_) => {}
                Err(cause) => return Err(cause),
            }
            let permit = match sender.reserve().await {
                Ok(permit) => permit,
                Err(_) => return Ok(()),
            };
            let parsed = Request::parse(&line).and_then(|request| backend.accept(request));
            let backend = backend.clone();
            // No await between spawning and sending: cancellation cannot detach accepted work.
            permit.send(tokio::spawn(async move {
                match parsed {
                    Ok(accepted) => backend.execute(accepted).await,
                    Err(cause) => Envelope::failure(cause),
                }
            }));
        }
    });
    while let Some(task) = receiver.recv().await {
        let response = match task.await {
            Ok(response) => response,
            Err(cause) => Envelope::failure(WireError::internal(cause)),
        };
        let write = async {
            output.write_all(&encode_response(&response)).await?;
            output.flush().await
        }
        .await;
        if let Err(cause) = write {
            reader.abort();
            // Finish already accepted transactions, including compensation, before exit.
            while let Some(task) = receiver.recv().await {
                let _ = task.await;
            }
            return Err(cause);
        }
    }
    reader.await.map_err(io::Error::other)?
}

/// Keep diagnostics on stderr; there is no protocol response possible on broken stdout.
pub fn report_io_failure(cause: &io::Error) -> WireError {
    WireError::new(
        ErrorCode::Internal,
        "Protocol stream failed",
        format!("{}:{}: {cause}", file!(), line!()),
    )
}
