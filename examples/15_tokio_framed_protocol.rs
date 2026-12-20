//! Example 15: A Protocol with Start, End and Checksum Bytes.
//! Run with: `cargo run --example 15_tokio_framed_protocol --features tokio -- COM3 COM6`
//!
//! Many instruments frame each message as a start byte, the payload, an end
//! byte and a checksum:
//!
//! ```text
//! STX (0x02) | payload | ETX (0x03) | checksum (XOR of the payload bytes)
//! ```
//!
//! This example writes a tokio-util codec for that format and shows what the
//! built-in codecs can't do:
//!
//! - **Resync:** bytes before a start byte are skipped, and a frame cut off by
//!   a new start byte is dropped, so connecting halfway through a message
//!   costs one message, not the whole stream.
//! - **Length limit:** a frame that never ends is dropped once it passes the
//!   limit, instead of growing the buffer forever.
//! - **Checksum:** a corrupted frame is dropped without losing sync.
//! - **Encoding:** outgoing frames are built by the same codec.
//!
//! The "device" on port B first sends some noise and a corrupted frame, then
//! answers requests, so all of that is visible.
//!
//! ## Note
//!
//! A codec that returns an error ends its `Framed` stream for good. Bad frames
//! are a normal event on a serial line, so this codec drops and counts them
//! instead; read the count with `framed.codec()`.
//!
//! The payload must not contain STX or ETX, which is true of the text
//! protocols this format is used for. Binary payloads need byte stuffing
//! (an escape byte before any STX, ETX or escape in the payload).
//!
//! For blocking code, std's `BufRead` does the same job:
//!
//! ```ignore
//! reader.skip_until(STX)?;                 // resync
//! let mut frame = Vec::new();
//! reader.read_until(ETX, &mut frame)?;     // payload + ETX
//! frame.pop();
//! let mut checksum = [0];
//! reader.read_exact(&mut checksum)?;
//! ```
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a virtual pair (com0com on Windows, socat on Linux and
//! macOS). Pass their names as the two arguments (default `COM3` and `COM6`;
//! on Linux and macOS, paths such as `/dev/ttyUSB0` or `/dev/cu.usbserial-130`).

use futures_util::{SinkExt, StreamExt};
use serial_stream::Result;
use serial_stream::tokio::{AsyncWriteExt, SerialStream};
use std::io;
use std::time::Duration;
use tokio_util::bytes::{Buf, BufMut, BytesMut};
use tokio_util::codec::{Decoder, Encoder, Framed};

const STX: u8 = 0x02;
const ETX: u8 = 0x03;

/// Frames `STX payload ETX checksum`, where the checksum is the XOR of the
/// payload bytes.
#[derive(Debug, Clone)]
struct StxEtxCodec {
    max_payload: usize,
    /// Frames dropped so far: bad checksum, cut off, or too long.
    dropped: usize,
}

impl StxEtxCodec {
    fn new(max_payload: usize) -> Self {
        Self {
            max_payload,
            dropped: 0,
        }
    }
}

fn checksum(payload: &[u8]) -> u8 {
    payload.iter().fold(0, |sum, byte| sum ^ byte)
}

impl Decoder for StxEtxCodec {
    type Item = Vec<u8>;
    type Error = io::Error;

    fn decode(&mut self, buf: &mut BytesMut) -> io::Result<Option<Vec<u8>>> {
        loop {
            // 1. Resync: throw away everything before the next STX.
            match buf.iter().position(|&byte| byte == STX) {
                Some(start) => buf.advance(start),
                None => {
                    buf.clear();
                    return Ok(None);
                }
            }

            // 2. Find where this frame ends. A payload never contains STX, so
            //    an STX before the ETX means this frame was cut off: drop it
            //    and start again from the new STX.
            let end = match buf[1..].iter().position(|&b| b == STX || b == ETX) {
                Some(i) if buf[i + 1] == STX => {
                    self.dropped += 1;
                    buf.advance(i + 1);
                    continue;
                }
                Some(i) => i + 1,
                // No end yet: wait for more bytes, unless the frame is
                // already too long. Then skip this STX and resync.
                None if buf.len() > self.max_payload + 1 => {
                    self.dropped += 1;
                    buf.advance(1);
                    continue;
                }
                None => return Ok(None),
            };

            // 3. The checksum byte follows the ETX.
            if buf.len() < end + 2 {
                return Ok(None);
            }
            let frame = buf.split_to(end + 2);
            let payload = &frame[1..end];

            // 4. Drop a corrupted or oversized frame and look for the next one.
            if payload.len() > self.max_payload || checksum(payload) != frame[end + 1] {
                self.dropped += 1;
                continue;
            }
            return Ok(Some(payload.to_vec()));
        }
    }
}

impl Encoder<&[u8]> for StxEtxCodec {
    type Error = io::Error;

    fn encode(&mut self, payload: &[u8], buf: &mut BytesMut) -> io::Result<()> {
        if payload.len() > self.max_payload || payload.iter().any(|&b| b == STX || b == ETX) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "payload is too long or contains STX or ETX",
            ));
        }
        buf.reserve(payload.len() + 3);
        buf.put_u8(STX);
        buf.put_slice(payload);
        buf.put_u8(ETX);
        buf.put_u8(checksum(payload));
        Ok(())
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    let codec = StxEtxCodec::new(64);
    let mut client = Framed::new(SerialStream::open(&port_a)?, codec.clone());
    let mut device = Framed::new(SerialStream::open(&port_b)?, codec);

    // 1. The "device" starts with junk on the line: noise, then a frame whose
    //    checksum is wrong. It writes these raw, past its codec.
    let device_task = tokio::spawn(async move {
        let junk = [b"\x7fnoise".as_slice(), &[STX], b"BROKEN", &[ETX, 0x00]].concat();
        device.get_mut().write_all(&junk).await?;

        // 2. Then it answers each request in a proper frame.
        while let Some(request) = device.next().await {
            let request = request?;
            let reply = format!("ok: {}", String::from_utf8_lossy(&request));
            device.send(reply.as_bytes()).await?;
            if request == b"BYE" {
                break;
            }
        }
        Ok::<_, io::Error>(())
    });

    // 3. The client sends requests and reads replies. The junk arrives first,
    //    and the codec skips it.
    for request in [b"READ TEMP".as_slice(), b"READ PRESSURE", b"BYE"] {
        client.send(request).await?;
        println!("Sent:  {}", String::from_utf8_lossy(request));

        match tokio::time::timeout(Duration::from_secs(2), client.next()).await {
            Ok(Some(reply)) => println!("Reply: {}", String::from_utf8_lossy(&reply?)),
            Ok(None) => break,
            Err(_) => {
                println!("No reply within 2 s. Are the ports connected?");
                break;
            }
        }
    }

    // 4. The codec counted what it dropped: here, the corrupted frame.
    println!("Dropped {} bad frame(s).", client.codec().dropped);

    device_task.await.map_err(io::Error::other)??;
    Ok(())
}
