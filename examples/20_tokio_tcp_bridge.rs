//! Example 20: A Serial-to-TCP Bridge.
//! Run with: `cargo run --example 20_tokio_tcp_bridge --features tokio -- COM3 7000`
//!
//! This example makes a serial port reachable over the network, like
//! `ser2net`. A program on another machine connects to the TCP port, and
//! everything it sends goes out of the serial port, and everything the serial
//! port receives goes back to it.
//!
//! One client at a time: the serial port stays open, and when a client
//! disconnects, the bridge waits for the next.
//!
//! ## Note
//!
//! This listens on `127.0.0.1`, this machine only. To reach it from other
//! machines, listen on `0.0.0.0` instead, but anyone who can reach that TCP
//! port can then talk to your device: there is no password or encryption.
//!
//! Bytes the device sends while no client is connected wait in the driver,
//! and the next client receives them.
//!
//! ## PREREQUISITE
//!
//! A serial port with a device on it, or two ports wired to each other with a
//! terminal (such as PuTTY) on the other one. Pass the port name and a TCP
//! port number as the arguments (default `COM3` and 7000). Then connect with
//! `nc 127.0.0.1 7000` on Linux and macOS, or PuTTY in "Raw" mode on
//! Windows. Press Ctrl+C to stop.

use serial_stream::Result;
use serial_stream::tokio::SerialStream;
use tokio::io::{self, copy};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port = args.next().unwrap_or_else(|| "COM3".to_owned());
    let tcp_port: u16 = args.next().and_then(|p| p.parse().ok()).unwrap_or(7000);

    // 1. Open the serial port once, for the life of the bridge.
    let mut serial = SerialStream::open(port.as_str())?;
    let listener = TcpListener::bind(("127.0.0.1", tcp_port)).await?;
    println!("Bridging {port} to 127.0.0.1:{tcp_port}. Press Ctrl+C to stop.");

    loop {
        // 2. Wait for a client.
        let (mut client, address) = listener.accept().await?;
        println!("{address} connected");

        // 3. Copy both ways until the client disconnects. The serial port
        //    never ends on its own, so stop as soon as either copy ends.
        let (mut from_client, mut to_client) = client.split();
        let (mut from_serial, mut to_serial) = io::split(&mut serial);
        let result = tokio::select! {
            result = copy(&mut from_client, &mut to_serial) => result,
            result = copy(&mut from_serial, &mut to_client) => result,
        };
        match result {
            Ok(_) => println!("{address} disconnected"),
            // A client that drops the connection abruptly ends up here. So
            // does an unplugged adapter, after which every client is dropped
            // at once; `07_reconnect` shows how to open the port again.
            Err(e) => println!("{address} disconnected: {e}"),
        }
    }
}
