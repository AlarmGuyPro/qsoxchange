//! FLRig XML-RPC interface (default port 12345).

use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

const TIMEOUT: Duration = Duration::from_secs(2);

pub struct Client {
    host: String,
    port: u16,
    /// FLRig refused `rig.get_ptt`: not asked again.
    no_ptt: bool,
}

/// The first `<value>` in an XML-RPC response, with any type tags removed.
fn parse_value(xml: &str) -> Option<String> {
    let start = xml.find("<value>")? + "<value>".len();
    let end = start + xml[start..].find("</value>")?;
    let mut out = String::new();
    let mut in_tag = false;
    for c in xml[start..end].chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    Some(out.trim().to_string())
}

fn content_length(headers: &str) -> Option<usize> {
    headers.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case("content-length")
            .then(|| v.trim().parse().ok())
            .flatten()
    })
}

impl Client {
    pub async fn connect(host: &str, port: u16) -> Result<Self, String> {
        let client = Client {
            host: host.to_string(),
            port,
            no_ptt: false,
        };
        client.call("rig.get_xcvr").await?;
        Ok(client)
    }

    async fn call(&self, method: &str) -> Result<String, String> {
        self.call_with(method, "").await
    }

    /// Call an XML-RPC method; `params` is the inside of its `<params>` element.
    async fn call_with(&self, method: &str, params: &str) -> Result<String, String> {
        let body = format!(
            "<?xml version=\"1.0\"?><methodCall><methodName>{method}</methodName><params>{params}</params></methodCall>"
        );
        let request = format!(
            "POST /RPC2 HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.host,
            self.port,
            body.len()
        );
        let exchange = async {
            let mut stream = TcpStream::connect((self.host.as_str(), self.port))
                .await
                .map_err(|e| format!("FLRig at {}:{}: {e}", self.host, self.port))?;
            stream.write_all(request.as_bytes()).await.map_err(|e| e.to_string())?;
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = stream.read(&mut chunk).await.map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf);
                if let Some(split) = text.find("\r\n\r\n")
                    && let Some(len) = content_length(&text[..split])
                    && buf.len() >= split + 4 + len
                {
                    break;
                }
            }
            Ok::<_, String>(String::from_utf8_lossy(&buf).into_owned())
        };
        let response = timeout(TIMEOUT, exchange)
            .await
            .map_err(|_| format!("FLRig at {}:{} did not answer", self.host, self.port))??;
        if response.contains("<fault>") {
            return Err(format!("FLRig error calling {method}"));
        }
        parse_value(&response).ok_or_else(|| format!("Unexpected reply from FLRig to {method}"))
    }

    /// Key or unkey the transmitter.
    pub async fn set_ptt(&mut self, on: bool) -> Result<(), String> {
        let param = format!("<param><value><i4>{}</i4></value></param>", u8::from(on));
        // set_ptt returns nothing, which FLRig sends as an empty value.
        match self.call_with("rig.set_ptt", &param).await {
            Err(e) if e.starts_with("Unexpected reply") => Ok(()),
            other => other.map(|_| ()),
        }
    }

    /// A call that answers with nothing (sent by FLRig as an empty value) on success.
    async fn set(&self, method: &str, param: &str) -> Result<(), String> {
        match self.call_with(method, param).await {
            Err(e) if e.starts_with("Unexpected reply") => Ok(()),
            Err(e) if e.starts_with("FLRig error") => Err(format!(
                "FLRig wouldn't send CW ({method}): it needs FLRig 1.4 or later with its CW keyer (CW I/O) set up, \
                 or use a WinKeyer (the Keyer tab of Settings)"
            )),
            other => other.map(|_| ()),
        }
    }

    /// Send CW with FLRig's own keyer (its CW I/O), at `wpm`.
    pub async fn send_cw(&mut self, text: &str, wpm: u32) -> Result<(), String> {
        let int = |n: u32| format!("<param><value><i4>{n}</i4></value></param>");
        // The text has only letters, figures and a few signs (cw::clean), nothing XML would mind.
        let string = format!("<param><value><string>{text}</string></value></param>");
        self.set("rig.cwio_set_wpm", &int(wpm)).await?;
        self.set("rig.cwio_text", &string).await?;
        self.set("rig.cwio_send", &int(1)).await
    }

    /// Stop FLRig's keyer.
    pub async fn stop_cw(&mut self) -> Result<(), String> {
        self.set("rig.cwio_send", "<param><value><i4>0</i4></value></param>").await
    }

    /// Tune to `hz`, after setting `mode` (CW, USB or LSB) if given; a mode FLRig won't take is left as it is.
    pub async fn tune(&mut self, hz: u64, mode: Option<&str>) -> Result<(), String> {
        // These answer with nothing, which FLRig sends as an empty value.
        let quiet = |r: Result<String, String>| match r {
            Err(e) if e.starts_with("Unexpected reply") => Ok(()),
            other => other.map(|_| ()),
        };
        if let Some(m) = mode {
            let _ = quiet(self.call_with("rig.set_mode", &format!("<param><value><string>{m}</string></value></param>")).await);
        }
        quiet(self.call_with("rig.set_frequency", &format!("<param><value><double>{hz}.0</double></value></param>")).await)
            .map_err(|e| format!("FLRig wouldn't tune the radio: {e}"))
    }

    /// Whether the radio is transmitting, or None if FLRig can't say (then it isn't asked again).
    pub async fn get_ptt(&mut self) -> Option<bool> {
        if self.no_ptt {
            return None;
        }
        match self.call("rig.get_ptt").await {
            Ok(v) => v.trim().parse::<u8>().ok().map(|p| p != 0),
            Err(_) => {
                self.no_ptt = true;
                None
            }
        }
    }

    pub async fn poll(&mut self) -> Result<(u64, String), String> {
        let freq = self.call("rig.get_vfo").await?;
        let hz = freq
            .parse::<f64>()
            .map_err(|_| format!("Unexpected frequency from FLRig: {freq}"))? as u64;
        let mode = self.call("rig.get_mode").await?;
        Ok((hz, mode))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        let xml = "<?xml version=\"1.0\"?><methodResponse><params><param><value><string>USB</string></value></param></params></methodResponse>";
        assert_eq!(parse_value(xml).as_deref(), Some("USB"));
        let xml = "<methodResponse><params><param><value>14074000</value></param></params></methodResponse>";
        assert_eq!(parse_value(xml).as_deref(), Some("14074000"));
        assert_eq!(content_length("HTTP/1.1 200 OK\r\nContent-Length: 42"), Some(42));
    }
}
