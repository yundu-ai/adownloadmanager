//! Chrome/Firefox Native Messaging 4-byte little-endian length-prefixed framing,
//! reused both on `stdio` (browser <-> `adm-native-host`) and on the local Named Pipe
//! (`adm-native-host` <-> `adm-daemon`).

use serde::de::DeserializeOwned;
use serde::Serialize;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Chrome enforces a 1 MiB maximum message size for Native Messaging host -> browser.
pub const MAX_NATIVE_MESSAGE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Error)]
pub enum FrameError {
    #[error("EOF reached cleanly")]
    Eof,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("message length {0} exceeds maximum {MAX_NATIVE_MESSAGE_BYTES}")]
    MessageTooLarge(usize),
}

/// Async read of one length-prefixed JSON frame (`[u32 LE length][UTF-8 JSON payload]`).
pub async fn read_frame_async<R, T>(reader: &mut R) -> Result<T, FrameError>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Err(FrameError::Eof),
        Err(e) => return Err(FrameError::Io(e)),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_NATIVE_MESSAGE_BYTES {
        return Err(FrameError::MessageTooLarge(len));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;
    Ok(serde_json::from_slice(&payload)?)
}

/// Async write of one length-prefixed JSON frame (`[u32 LE length][UTF-8 JSON payload]`).
pub async fn write_frame_async<W, T>(writer: &mut W, msg: &T) -> Result<(), FrameError>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let payload = serde_json::to_vec(msg)?;
    if payload.len() > MAX_NATIVE_MESSAGE_BYTES {
        return Err(FrameError::MessageTooLarge(payload.len()));
    }
    let len_bytes = (payload.len() as u32).to_le_bytes();
    writer.write_all(&len_bytes).await?;
    writer.write_all(&payload).await?;
    writer.flush().await?;
    Ok(())
}

/// Synchronous read for blocking `std::io::stdin()` in `adm-native-host`.
pub fn read_frame_sync<R: std::io::Read, T: DeserializeOwned>(reader: &mut R) -> Result<T, FrameError> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Err(FrameError::Eof),
        Err(e) => return Err(FrameError::Io(e)),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_NATIVE_MESSAGE_BYTES {
        return Err(FrameError::MessageTooLarge(len));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    Ok(serde_json::from_slice(&payload)?)
}

/// Synchronous write for blocking `std::io::stdout()` in `adm-native-host`.
pub fn write_frame_sync<W: std::io::Write, T: Serialize>(
    writer: &mut W,
    msg: &T,
) -> Result<(), FrameError> {
    let payload = serde_json::to_vec(msg)?;
    if payload.len() > MAX_NATIVE_MESSAGE_BYTES {
        return Err(FrameError::MessageTooLarge(payload.len()));
    }
    writer.write_all(&(payload.len() as u32).to_le_bytes())?;
    writer.write_all(&payload)?;
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Envelope, MessageBody};

    #[tokio::test]
    async fn roundtrips_native_messaging_frame() {
        let msg = Envelope::request(
            42,
            MessageBody::Hello {
                client_version: "0.1.0".into(),
                browser: "chrome".into(),
                auth_token: Some("tok".into()),
            },
        );
        let mut buf = Vec::new();
        write_frame_async(&mut buf, &msg).await.unwrap();

        let declared_len = u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize;
        assert_eq!(declared_len, buf.len() - 4);

        let mut cursor = std::io::Cursor::new(buf);
        let decoded: Envelope = read_frame_async(&mut cursor).await.unwrap();
        assert_eq!(decoded.seq, 42);
    }
}
