//! Where the station is, from a GPS receiver plugged in by USB or paired by Bluetooth: one that sends NMEA
//! sentences ($GPGGA, $GNRMC and the like) over a serial port. Only ports that say they're a GPS are opened, so a
//! radio's CAT or keying port is never touched (opening one can key the transmitter).

use serde::Serialize;
use std::io::Read;
use std::time::{Duration, Instant};

/// A position from the GPS.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fix {
    pub latitude: f64,
    pub longitude: f64,
    /// The serial port it came from.
    pub port: String,
}

/// Words in a port's name or USB description that say it's a GPS.
const GPS_WORDS: [&str; 5] = ["gps", "gnss", "u-blox", "ublox", "nmea"];
/// USB vendors that make only GPS receivers: u-blox, and GlobalSat's (Prolific's GPS-only id).
const GPS_VENDORS: [(u16, Option<u16>); 2] = [(0x1546, None), (0x067b, Some(0xaaa0))];

/// The serial ports that say they're a GPS, by name (a Bluetooth GPS on a Mac is /dev/cu.GPS-xxxx) or by USB id
/// and description.
pub fn gps_ports() -> Vec<String> {
    // The automated tests' pretend GPS: a pseudo-terminal sending NMEA.
    #[cfg(debug_assertions)] // Only in debug (test) builds, never in a release.
    if let Ok(port) = std::env::var("QSOXCHANGE_TEST_GPS_PORT") {
        return vec![port];
    }
    let Ok(ports) = serialport::available_ports() else { return Vec::new() };
    ports
        .into_iter()
        .filter(|p| {
            let named = |s: &str| GPS_WORDS.iter().any(|w| s.to_ascii_lowercase().contains(w));
            named(&p.port_name)
                || match &p.port_type {
                    serialport::SerialPortType::UsbPort(u) => {
                        GPS_VENDORS.iter().any(|(v, pid)| u.vid == *v && pid.is_none_or(|pid| u.pid == pid))
                            || [&u.product, &u.manufacturer].into_iter().flatten().any(|s| named(s))
                    }
                    _ => false,
                }
        })
        // On a Mac each device has a tty. and a cu. port: the cu. one doesn't wait for a carrier.
        .filter(|p| !p.port_name.starts_with("/dev/tty.") || !cfg!(target_os = "macos"))
        .map(|p| p.port_name)
        .collect()
}

/// Read a position from the first GPS port that gives one, trying the usual speeds, within about `wait` per port.
pub fn read_fix(wait: Duration) -> Option<Fix> {
    for port in gps_ports() {
        for baud in [9600, 4800, 38400] {
            if let Some((latitude, longitude)) = read_port(&port, baud, wait) {
                return Some(Fix { latitude, longitude, port });
            }
        }
    }
    None
}

fn read_port(path: &str, baud: u32, wait: Duration) -> Option<(f64, f64)> {
    let mut port = serialport::new(path, baud).timeout(Duration::from_millis(300)).open().ok()?;
    let start = Instant::now();
    let mut text = String::new();
    let mut buf = [0u8; 512];
    let mut saw_nmea = false;
    while start.elapsed() < wait {
        match port.read(&mut buf) {
            Ok(n) if n > 0 => text.push_str(&String::from_utf8_lossy(&buf[..n])),
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => continue,
            // Unplugged mid-read, or another error: no fix from this port (rather than retrying flat out).
            Err(_) => return None,
        }
        while let Some(end) = text.find('\n') {
            let line: String = text.drain(..=end).collect();
            let line = line.trim();
            if line.starts_with('$') {
                saw_nmea = true;
            }
            if let Some(fix) = parse_sentence(line) {
                return Some(fix);
            }
        }
        // Nothing that looks like NMEA after a second: likely the wrong speed.
        if !saw_nmea && start.elapsed() > Duration::from_secs(1) && text.len() > 64 {
            return None;
        }
    }
    None
}

/// A position from one NMEA sentence: GGA with a fix, or RMC marked valid. The checksum is checked when present.
pub fn parse_sentence(line: &str) -> Option<(f64, f64)> {
    let body = line.trim().strip_prefix('$')?;
    let body = match body.split_once('*') {
        Some((b, sum)) => {
            let want = u8::from_str_radix(sum.get(..2)?, 16).ok()?;
            (b.bytes().fold(0u8, |a, c| a ^ c) == want).then_some(b)?
        }
        None => body,
    };
    let f: Vec<&str> = body.split(',').collect();
    let kind = f.first()?.get(2..)?;
    let (lat, ns, lon, ew) = match kind {
        "GGA" if f.get(6).and_then(|q| q.parse::<u8>().ok()).unwrap_or(0) > 0 => (f.get(2)?, f.get(3)?, f.get(4)?, f.get(5)?),
        "RMC" if f.get(2) == Some(&"A") => (f.get(3)?, f.get(4)?, f.get(5)?, f.get(6)?),
        _ => return None,
    };
    let deg = |v: &str, digits: usize, neg: bool| -> Option<f64> {
        let d: f64 = v.get(..digits)?.parse().ok()?;
        let m: f64 = v.get(digits..)?.parse().ok()?;
        let x = d + m / 60.0;
        Some(if neg { -x } else { x })
    };
    Some((deg(lat, 2, *ns == "S")?, deg(lon, 3, *ew == "W")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nmea_positions() {
        // GGA with a fix, and its checksum.
        let gga = "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47";
        let (lat, lon) = parse_sentence(gga).unwrap();
        assert!((lat - 48.1173).abs() < 1e-4 && (lon - 11.516_667).abs() < 1e-4);
        // RMC, valid, south and west; and a newer receiver's GN talker.
        let (lat, lon) = parse_sentence("$GNRMC,081836,A,3545.900,N,08215.912,W,000.0,360.0,151226,,,A").unwrap();
        assert!((lat - 35.765).abs() < 1e-3 && (lon + 82.2652).abs() < 1e-3);
        let (lat, _) = parse_sentence("$GPRMC,081836,A,3352.128,S,15112.558,E,0,0,151226,,").unwrap();
        assert!(lat < -33.8);
        // No fix yet, a bad checksum, and other sentences give nothing.
        assert!(parse_sentence("$GPGGA,123519,,,,,0,00,,,M,,M,,").is_none());
        assert!(parse_sentence("$GPRMC,081836,V,3545.900,N,08215.912,W,0,0,151226,,").is_none());
        assert!(parse_sentence("$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*48").is_none());
        assert!(parse_sentence("$GPGSV,3,1,11,03,03,111,00").is_none());
    }
}
