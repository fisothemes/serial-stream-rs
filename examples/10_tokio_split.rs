use serial_stream::{
    BaudRate, Result,
    tokio::{AsyncBufReadExt, AsyncWriteExt, BufReader, SerialStream},
};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<()> {
    let stream = SerialStream::open(("COM3", BaudRate::B9600))?;
    let (reader, mut writer) = stream.try_split()?;

    let reader_task = tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Some(line) = lines.next_line().await? {
            match line.trim() {
                "exit" => break,
                line => println!("Reader: {line}"),
            }
        }
        Ok::<_, std::io::Error>(())
    });

    writer.write_all(b"Hello, there!\r\n").await?;
    writer.flush().await?;

    // No read timeouts in async code: wrap the wait instead.
    match tokio::time::timeout(Duration::from_secs(10), reader_task).await {
        Ok(joined) => joined.map_err(std::io::Error::other)??,
        Err(_) => println!("No 'exit' within 10 s"),
    }

    Ok(())
}
