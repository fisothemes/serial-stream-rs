use serial_stream::{Result, blocking::SerialStream};

fn main() -> Result<()> {
    let ports = SerialStream::available_ports::<String>()?;

    for port in ports {
        println!("Found port: {}", port);
    }

    Ok(())
}
