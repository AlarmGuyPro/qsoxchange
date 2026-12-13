//! UltraBeam antennas: the RCU-06 controller on its USB port (a serial port at 19200, 8N1).
//!
//! The controller answers packets: STX (F5), a sequence number, a command, its data, a checksum, ETX (FA).
//! An STX, ETX or DLE (F6) between them is sent as a DLE and the byte without its top bit. The checksum
//! starts at 55 and, for each byte from the sequence number on, is XORed with it and then incremented;
//! counted the same way over a whole packet, checksum included, it comes to 1. The reply has the same
//! sequence number, and a result (0 done, 1 unknown command, 2 bad value, 3 failed) in place of the command.
//! A sequence number with its top bit set isn't done twice: a retry after a lost reply is only answered.
//!
//! Commands used here: 1 status, 2 retract the elements, 3 go to a frequency (kHz, low byte first) with a
//! direction (0 normal, 1 180°, 2 both ways), and 10 how far the elements have to move.
//!
//! As Ultrabeam's "RCU-06 – USB port description" (version 1.1, December 2019) has it, checked against it.

use super::{AntennaStatus, Controller, Report};
use std::time::{Duration, Instant};

const STX: u8 = 0xF5;
const ETX: u8 = 0xFA;
const DLE: u8 = 0xF6;

const CMD_STATUS: u8 = 1;
const CMD_RETRACT: u8 = 2;
const CMD_FREQUENCY: u8 = 3;
const CMD_PROGRESS: u8 = 10;

/// How long an answer is waited for, and how many times a packet is sent before giving up.
const REPLY_WAIT: Duration = Duration::from_millis(1500);
const TRIES: usize = 3;
// ── Packets ─────────────────────────────────────────────────────────────────

fn quote(out: &mut Vec<u8>, b: u8) {
    if b == STX || b == ETX || b == DLE {
        out.push(DLE);
        out.push(b & 0x7F);
    } else {
        out.push(b);
    }
}

/// A packet to send: sequence number, command, data, checksum, framed and quoted.
fn encode(seq: u8, com: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![STX];
    let mut chk: u8 = 0x55;
    for &b in [seq, com].iter().chain(data) {
        chk = (chk ^ b).wrapping_add(1);
        quote(&mut out, b);
    }
    quote(&mut out, chk);
    out.push(ETX);
    out
}

/// Picks packets out of the bytes as they arrive. Each is its sequence number, result code and data.
#[derive(Default)]
struct Decoder {
    open: bool,
    dle: bool,
    chk: u8,
    buf: Vec<u8>,
}

/// More than any reply is: anything longer is noise.
const MAX_PACKET: usize = 256;

impl Decoder {
    fn push(&mut self, b: u8) -> Option<(u8, u8, Vec<u8>)> {
        match b {
            STX => {
                self.open = true;
                self.dle = false;
                self.chk = 0x55;
                self.buf.clear();
            }
            ETX => {
                let good = self.open && self.chk == 1 && self.buf.len() >= 3;
                self.open = false;
                if good {
                    // The last byte is the checksum.
                    let data = self.buf[2..self.buf.len() - 1].to_vec();
                    return Some((self.buf[0], self.buf[1], data));
                }
            }
            _ if !self.open => {}
            DLE => self.dle = true,
            _ => {
                let b = if std::mem::take(&mut self.dle) { b | 0x80 } else { b };
                self.chk = (self.chk ^ b).wrapping_add(1);
                self.buf.push(b);
                if self.buf.len() > MAX_PACKET {
                    self.open = false;
                }
            }
        }
        None
    }
}

/// What the status command says.
#[derive(Debug, Clone, PartialEq)]
struct Status {
    firmware: String,
    /// 0 when working normally, else one of the controller's own setup screens.
    operation: u8,
    freq_khz: u32,
    direction: u8,
    off: bool,
    moving: bool,
    min_mhz: u8,
    max_mhz: u8,
}

fn parse_status(d: &[u8]) -> Option<Status> {
    if d.len() < 12 {
        return None;
    }
    Some(Status {
        // The minor revision's two digits are the byte's two hex digits: 4.42 comes as 0x04, 0x42.
        firmware: format!("{:x}.{:02x}", d[1], d[0]),
        operation: d[2],
        freq_khz: u32::from(d[3]) | u32::from(d[4]) << 8,
        direction: d[6] & 0x0F,
        off: d[7] & 0x02 != 0,
        moving: d[9] != 0,
        min_mhz: d[10],
        max_mhz: d[11],
    })
}

/// How far through a move (0 to 100), or None when nothing is moving. Command 10 answers "the total distance to
/// travel, in mm, and its completion status in units/60": the total isn't 0 while it moves, and the completion goes
/// from 0 up to 60, whatever the distance.
fn parse_progress(d: &[u8]) -> Option<u8> {
    if d.len() < 4 {
        return None;
    }
    let total = u16::from(d[0]) | u16::from(d[1]) << 8;
    let done = u16::from(d[2]) | u16::from(d[3]) << 8;
    (total != 0).then(|| (done.min(60) * 100 / 60) as u8)
}

/// A command's data asking for a frequency and direction.
fn frequency_data(khz: u32, direction: u8) -> [u8; 3] {
    [(khz & 0xFF) as u8, (khz >> 8 & 0xFF) as u8, direction]
}

fn result_text(code: u8) -> &'static str {
    match code {
        1 => "the controller doesn't know that command (update its firmware?)",
        2 => "the controller can't do that: outside the antenna's range",
        3 => "the controller couldn't do it",
        _ => "the controller answered with an unknown code",
    }
}

// ── The controller ──────────────────────────────────────────────────────────

pub(super) struct Rcu {
    port: Box<dyn serialport::SerialPort>,
    name: String,
    seq: u8,
    decoder: Decoder,
}

impl Rcu {
    pub(super) fn open(name: &str) -> Result<Self, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Choose the UltraBeam controller's port in Antenna…".into());
        }
        let port = serialport::new(name, 19200)
            .data_bits(serialport::DataBits::Eight)
            .stop_bits(serialport::StopBits::One)
            .parity(serialport::Parity::None)
            .flow_control(serialport::FlowControl::None)
            .timeout(Duration::from_millis(100))
            .open()
            .map_err(|e| format!("UltraBeam controller on {name}: {e}"))?;
        // A different start each time: the controller ignores a move with the same number as the last one it did
        // (taking it for a retry), and the last session's last move could have had the first number of this one.
        let seq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos()) as u8 & 0x7F;
        Ok(Rcu { port, name: name.into(), seq, decoder: Decoder::default() })
    }

    /// Send a command and wait for its answer; tried a few times. A command that moves the antenna is
    /// sent so the controller won't do it twice if only the answer was lost.
    fn ask(&mut self, com: u8, data: &[u8]) -> Result<Vec<u8>, String> {
        self.seq = (self.seq + 1) & 0x7F;
        let seq = if com == CMD_RETRACT || com == CMD_FREQUENCY { self.seq | 0x80 } else { self.seq };
        let packet = encode(seq, com, data);
        for _ in 0..TRIES {
            let _ = self.port.clear(serialport::ClearBuffer::Input);
            self.decoder = Decoder::default();
            self.port.write_all(&packet).map_err(|e| format!("{}: {e}", self.name))?;
            let deadline = Instant::now() + REPLY_WAIT;
            let mut buf = [0u8; 64];
            while Instant::now() < deadline {
                match self.port.read(&mut buf) {
                    Ok(n) => {
                        for &b in &buf[..n] {
                            if let Some((s, code, data)) = self.decoder.push(b) {
                                if s != seq {
                                    continue;
                                }
                                return if code == 0 { Ok(data) } else { Err(result_text(code).into()) };
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(e) => return Err(format!("{}: {e}", self.name)),
                }
            }
        }
        Err(format!("The UltraBeam controller on {} didn't answer; is it switched on?", self.name))
    }
}

impl Controller for Rcu {
    fn report(&mut self) -> Result<Report, String> {
        let d = self.ask(CMD_STATUS, &[])?;
        let s = parse_status(&d).ok_or("The UltraBeam controller's status was too short: update its firmware?")?;
        let progress = if s.moving { self.ask(CMD_PROGRESS, &[]).ok().and_then(|d| parse_progress(&d)) } else { None };
        Ok(Report {
            firmware: s.firmware,
            freq_khz: s.freq_khz,
            direction: s.direction,
            moving: s.moving,
            progress,
            off: s.off,
            busy_setup: s.operation != 0,
            range_mhz: Some((s.min_mhz, s.max_mhz)),
            tracking: None,
        })
    }

    fn tune(&mut self, khz: u32, direction: u8, _last: &AntennaStatus) -> Result<(), String> {
        self.ask(CMD_FREQUENCY, &frequency_data(khz, direction)).map(|_| ())
    }

    fn retract(&mut self) -> Result<(), String> {
        self.ask(CMD_RETRACT, &[]).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8]) -> Vec<(u8, u8, Vec<u8>)> {
        let mut d = Decoder::default();
        bytes.iter().filter_map(|&b| d.push(b)).collect()
    }

    #[test]
    fn a_packet_reads_back() {
        let p = encode(5, CMD_FREQUENCY, &frequency_data(14_025, 1));
        assert_eq!((p[0], *p.last().unwrap()), (STX, ETX));
        assert_eq!(decode(&p), vec![(5, CMD_FREQUENCY, vec![0xC9, 0x36, 1])]);
    }

    #[test]
    fn framing_bytes_are_quoted() {
        // 245 (STX) as data goes as DLE 117, and comes back as 245.
        let p = encode(0x80 | 0x75, 0xF6, &[STX, ETX, DLE, 0x00]);
        assert!(p[1..p.len() - 1].iter().all(|&b| b != STX && b != ETX));
        assert_eq!(decode(&p), vec![(0xF5, 0xF6, vec![STX, ETX, DLE, 0x00])]);
    }

    #[test]
    fn a_bad_checksum_or_broken_packet_is_dropped() {
        let mut p = encode(1, CMD_STATUS, &[]);
        let n = p.len();
        p[n - 2] ^= 0x01;
        assert!(decode(&p).is_empty());
        // A packet cut off by a new STX: only the second counts.
        let mut two = encode(1, CMD_STATUS, &[1, 2]);
        two.truncate(3);
        two.extend(encode(2, 0, &[7]));
        assert_eq!(decode(&two), vec![(2, 0, vec![7])]);
        // Too short to be one.
        assert!(decode(&[STX, 0x01, ETX]).is_empty());
    }

    #[test]
    fn reads_the_status() {
        // Firmware 4.42, normal, 14.025 MHz (0x36C9), band 3, 180°, on, the first motor moving, 6 to 54 MHz.
        let r = parse_status(&[0x42, 0x04, 0, 0xC9, 0x36, 3, 0x01, 0, 0, 0x01, 6, 54, 99]).unwrap();
        assert_eq!(
            r,
            Status { firmware: "4.42".into(), operation: 0, freq_khz: 14_025, direction: 1, off: false, moving: true, min_mhz: 6, max_mhz: 54 }
        );
        assert!(parse_status(&[0, 0, 0, 0, 0, 0, 0, 0x02, 0, 0, 7, 54]).unwrap().off);
        // As an RCU-06 on 4.42 sends it (it showed as 4.66 when read as a decimal number).
        assert_eq!(parse_status(&[0x42, 0x04, 0, 0, 0, 0, 0, 0, 0, 0, 7, 54]).unwrap().firmware, "4.42");
        assert_eq!(parse_status(&[0x05, 0x05, 0, 0, 0, 0, 0, 0, 0, 0, 7, 54]).unwrap().firmware, "5.05");
        assert_eq!(parse_status(&[1, 2, 3]), None);
    }

    #[test]
    fn reads_the_progress() {
        assert_eq!(parse_progress(&[0, 0, 0, 0]), None);
        assert_eq!(parse_progress(&[0x10, 0x01, 30, 0]), Some(50));
        assert_eq!(parse_progress(&[1, 0, 60, 0]), Some(100));
    }
}
