//! Hamlib `rigctld` network protocol: https://hamlib.sourceforge.net/html/rigctld.1.html

use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::time::timeout;

const TIMEOUT: Duration = Duration::from_secs(2);

pub struct Client {
    stream: BufReader<TcpStream>,
    /// The radio (or its Hamlib driver) said it can't report PTT: not asked again.
    no_ptt: bool,
}

impl Client {
    pub async fn connect(host: &str, port: u16) -> Result<Self, String> {
        let stream = timeout(TIMEOUT, TcpStream::connect((host, port)))
            .await
            .map_err(|_| format!("rigctld at {host}:{port} did not answer"))?
            .map_err(|e| format!("rigctld at {host}:{port}: {e}"))?;
        Ok(Client {
            stream: BufReader::new(stream),
            no_ptt: false,
        })
    }

    async fn read_line(&mut self) -> Result<String, String> {
        self.read_line_within(TIMEOUT).await
    }

    async fn read_line_within(&mut self, wait: Duration) -> Result<String, String> {
        let mut line = String::new();
        let n = timeout(wait, self.stream.read_line(&mut line))
            .await
            .map_err(|_| "the radio didn't answer; check it's switched on and the baud rate".to_string())?
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("rigctld closed the connection".into());
        }
        let line = line.trim().to_string();
        if let Some(code) = line.strip_prefix("RPRT ") {
            return Err(rprt_text(code));
        }
        Ok(line)
    }

    async fn send(&mut self, cmd: &str) -> Result<(), String> {
        timeout(TIMEOUT, self.stream.get_mut().write_all(cmd.as_bytes()))
            .await
            .map_err(|_| "rigctld timed out".to_string())?
            .map_err(|e| e.to_string())
    }

    /// Key or unkey the transmitter.
    pub async fn set_ptt(&mut self, on: bool) -> Result<(), String> {
        self.send(if on { "T 1\n" } else { "T 0\n" }).await?;
        match self.read_line().await {
            // Set commands answer with RPRT 0 on success, which read_line treats as an error code.
            Err(e) if e == rprt_text("0") => Ok(()),
            Err(e) => Err(e),
            Ok(_) => Ok(()),
        }
    }

    /// A set command, answered by `RPRT 0` on success; waits up to `wait` for the answer.
    async fn set(&mut self, cmd: &str, wait: Duration) -> Result<(), String> {
        self.send(cmd).await?;
        match self.read_line_within(wait).await {
            Err(e) if e == rprt_text("0") => Ok(()),
            Err(e) => Err(e),
            Ok(_) => Ok(()),
        }
    }

    /// Send CW with the radio's keyer, at `wpm` where the radio lets its speed be set.
    pub async fn send_morse(&mut self, text: &str, wpm: u32) -> Result<(), String> {
        // Not every radio lets Hamlib set the keyer speed: send at its own speed then.
        let _ = self.set(&format!("L KEYSPD {wpm}\n"), TIMEOUT).await;
        // Some radios answer only once the message has been sent.
        let wait = crate::cw::duration(text, wpm) + TIMEOUT;
        self.set(&format!("b {text}\n"), wait).await.map_err(|e| {
            if e.contains("doesn't support") {
                "This radio can't send CW through Hamlib: use a WinKeyer (the Keyer tab of Settings)".to_string()
            } else {
                e
            }
        })
    }

    /// Tune to `hz`, after setting `mode` (Hamlib's name for it) if given. A mode the radio won't take is
    /// left as it is: the frequency is what was asked for.
    pub async fn tune(&mut self, hz: u64, mode: Option<&str>) -> Result<(), String> {
        if let Some(m) = mode {
            // A passband of -1 keeps the radio's filter; Hamlib before 4.0 doesn't know it, and takes 0 (its usual width).
            if self.set(&format!("M {m} -1\n"), TIMEOUT).await.is_err() {
                let _ = self.set(&format!("M {m} 0\n"), TIMEOUT).await;
            }
        }
        self.set(&format!("F {hz}\n"), TIMEOUT).await
    }

    /// Stop sending CW.
    pub async fn stop_morse(&mut self) -> Result<(), String> {
        self.set("\\stop_morse\n", TIMEOUT).await
    }

    /// Whether the radio is transmitting (Hamlib's `t`), or None if it can't say; a radio that answers with an
    /// error isn't asked again on this connection.
    pub async fn get_ptt(&mut self) -> Option<bool> {
        if self.no_ptt {
            return None;
        }
        if self.send("t\n").await.is_err() {
            return None;
        }
        match self.read_line().await {
            Ok(line) => line.trim().parse::<u8>().ok().map(|p| p != 0),
            Err(_) => {
                self.no_ptt = true;
                None
            }
        }
    }

    pub async fn poll(&mut self) -> Result<(u64, String), String> {
        self.send("f\n").await?;
        let freq = self.read_line().await?;
        let hz = freq
            .parse::<f64>()
            .map_err(|_| format!("Unexpected frequency from rigctld: {freq}"))? as u64;
        self.send("m\n").await?;
        let mode = self.read_line().await?;
        let _passband = self.read_line().await?;
        Ok((hz, mode))
    }
}

/// Hamlib's error codes, from rig.h.
fn rprt_text(code: &str) -> String {
    let what = match code.trim() {
        "-5" => "the radio didn't answer; is it switched on?",
        "-6" => "I/O error talking to the radio",
        "-8" => "the radio sent something unexpected; check the baud rate",
        "-11" => "the radio doesn't support that",
        _ => return format!("rigctld error {}", code.trim()),
    };
    format!("rigctld: {what}")
}
