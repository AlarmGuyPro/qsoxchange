//! Icom's CI-V: the messages an Icom radio takes and sends, here for the IC-705 over Bluetooth (rig/icom.rs).
//!
//! A message is FE FE, the address it's to, the one it's from, a command (and sub-command), data, FD. The IC-705 is
//! A4; a controller is E0. Frequencies are ten BCD digits, the lowest pair first (14.074 MHz is 00 40 07 14 00).
//! Over Bluetooth there's a pairing first, in messages of the radio's own (FE F1 00 6x … FD): see `pairing`.

/// The IC-705's address, as it comes set.
pub const IC705: u8 = 0xA4;
/// Ours, as a controller.
pub const CONTROLLER: u8 = 0xE0;

/// One message: who it's to and from, the command, and the rest (sub-command and data) before FD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub to: u8,
    pub from: u8,
    pub cmd: u8,
    pub data: Vec<u8>,
}

/// A message for the radio.
pub fn frame(to: u8, cmd: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFE, 0xFE, to, CONTROLLER, cmd];
    out.extend_from_slice(data);
    out.push(0xFD);
    out
}

/// What came in, sorted out: the CI-V messages, and the Bluetooth pairing's replies (their command byte, 61 to 64,
/// and what follows it). Whole messages are taken out of `buf`; a part one is left for the rest to come.
pub fn take_frames(buf: &mut Vec<u8>) -> (Vec<Frame>, Vec<(u8, Vec<u8>)>) {
    let mut frames = Vec::new();
    let mut pairing = Vec::new();
    loop {
        let Some(start) = buf.iter().position(|&b| b == 0xFE) else {
            buf.clear();
            break;
        };
        buf.drain(..start);
        let Some(end) = buf.iter().position(|&b| b == 0xFD) else { break };
        let msg: Vec<u8> = buf.drain(..=end).collect();
        match msg.as_slice() {
            // FE FE to from cmd … FD (a run of FEs before it is the radio's preamble).
            [0xFE, 0xFE, rest @ ..] => {
                let rest: Vec<u8> = rest.iter().copied().skip_while(|&b| b == 0xFE).collect();
                if let [to, from, cmd, data @ .., 0xFD] = rest.as_slice() {
                    frames.push(Frame { to: *to, from: *from, cmd: *cmd, data: data.to_vec() });
                }
            }
            [0xFE, 0xF1, 0x00, cmd, data @ .., 0xFD] => pairing.push((*cmd, data.to_vec())),
            _ => {}
        }
    }
    (frames, pairing)
}

/// The ten BCD digits of a frequency in Hz, lowest pair first.
pub fn freq_bcd(hz: u64) -> [u8; 5] {
    let mut out = [0u8; 5];
    let mut n = hz;
    for b in &mut out {
        let lo = (n % 10) as u8;
        n /= 10;
        let hi = (n % 10) as u8;
        n /= 10;
        *b = (hi << 4) | lo;
    }
    out
}

/// A frequency in Hz from its BCD digits (five bytes, lowest pair first), or None if they aren't BCD.
pub fn bcd_freq(bytes: &[u8]) -> Option<u64> {
    if bytes.len() != 5 {
        return None;
    }
    let mut hz = 0u64;
    for &b in bytes.iter().rev() {
        let (hi, lo) = (b >> 4, b & 0x0F);
        if hi > 9 || lo > 9 {
            return None;
        }
        hz = hz * 100 + u64::from(hi) * 10 + u64::from(lo);
    }
    Some(hz)
}

/// A number 0 to 9999 as two BCD bytes, highest first (a level: 0 to 255).
pub fn level_bcd(n: u16) -> [u8; 2] {
    let n = n.min(9999);
    let d = |x: u16| ((x / 10 % 10) << 4 | (x % 10)) as u8;
    [d(n / 100), d(n % 100)]
}

/// The radio's mode, from its code: as Hamlib names them, so the rest of QSOXchange reads them as it does any radio's.
pub fn mode_name(code: u8, data: bool) -> Option<&'static str> {
    Some(match (code, data) {
        (0x00, true) => "PKTLSB",
        (0x01, true) => "PKTUSB",
        (0x05, true) => "PKTFM",
        (0x00, _) => "LSB",
        (0x01, _) => "USB",
        (0x02, _) => "AM",
        (0x03, _) => "CW",
        (0x04, _) => "RTTY",
        (0x05, _) => "FM",
        (0x06, _) => "WFM",
        (0x07, _) => "CWR",
        (0x08, _) => "RTTYR",
        (0x17, _) => "DV",
        _ => return None,
    })
}

/// A mode's code, and whether it's the data mode of it, from its Hamlib name (as `tune` is given them).
pub fn mode_code(name: &str) -> Option<(u8, bool)> {
    Some(match name.trim().to_ascii_uppercase().as_str() {
        "LSB" => (0x00, false),
        "USB" => (0x01, false),
        "AM" => (0x02, false),
        "CW" => (0x03, false),
        "RTTY" => (0x04, false),
        "FM" => (0x05, false),
        "WFM" => (0x06, false),
        "CWR" => (0x07, false),
        "RTTYR" => (0x08, false),
        "DV" => (0x17, false),
        "PKTLSB" => (0x00, true),
        "PKTUSB" => (0x01, true),
        "PKTFM" => (0x05, true),
        _ => return None,
    })
}

/// Read the frequency, the mode, the data mode, and whether it's transmitting.
pub const READ_FREQ: u8 = 0x03;
pub const READ_MODE: u8 = 0x04;
pub const SET_FREQ: u8 = 0x05;
pub const SET_MODE: u8 = 0x06;
/// To the VFO (from a memory channel, which takes no frequency).
pub const VFO_MODE: u8 = 0x07;
/// The selected (00) or unselected (01) VFO's frequency: newer Icoms' own command for it.
pub const SET_VFO_FREQ: u8 = 0x25;
pub const LEVEL: u8 = 0x14;
pub const SEND_CW: u8 = 0x17;
pub const DATA_MODE: [u8; 2] = [0x1A, 0x06];
pub const PTT: [u8; 2] = [0x1C, 0x00];
/// The radio's answers: done, or not.
pub const OK: u8 = 0xFB;
pub const NG: u8 = 0xFA;

/// CW at `wpm` (6 to 48): the key speed level, 0 to 255.
pub fn wpm_level(wpm: u32) -> u16 {
    ((wpm.clamp(6, 48) - 6) * 255 / 42) as u16
}

/// CW text in the pieces the radio takes (30 characters at most), with only what it sends: letters, figures and
/// the signs it knows; the rest become spaces.
pub fn cw_pieces(text: &str) -> Vec<Vec<u8>> {
    let clean: Vec<u8> = text
        .to_ascii_uppercase()
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"/?.,-=+@ ".contains(&b) { b } else { b' ' })
        .collect();
    clean.chunks(30).map(<[u8]>::to_vec).collect()
}

/// The pairing over Bluetooth: this device's ID (36 characters, as a UUID is written), its name as the radio lists it
/// (16 characters), and the token. The radio answers each, and FE F1 00 64 FD once the CI-V is ours.
pub fn pairing(id: &str, name: &str) -> [Vec<u8>; 3] {
    let wrap = |cmd: u8, data: &[u8]| {
        let mut out = vec![0xFE, 0xF1, 0x00, cmd];
        out.extend_from_slice(data);
        out.push(0xFD);
        out
    };
    let mut id: Vec<u8> = id.bytes().filter(|b| b.is_ascii_graphic()).take(36).collect();
    id.resize(36, b'0');
    let mut name: Vec<u8> = name.bytes().map(|b| if b.is_ascii_graphic() { b } else { b' ' }).take(16).collect();
    name.resize(16, b' ');
    [wrap(0x61, &id), wrap(0x62, &name), wrap(0x63, &[0xEE, 0x39, 0x09, 0x10])]
}

/// The pairing's last reply: the CI-V is ours.
pub const ACCESS_GRANTED: u8 = 0x64;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequencies_as_bcd_both_ways() {
        assert_eq!(freq_bcd(14_074_000), [0x00, 0x40, 0x07, 0x14, 0x00]);
        assert_eq!(freq_bcd(7_144_500), [0x00, 0x45, 0x14, 0x07, 0x00]);
        assert_eq!(freq_bcd(432_100_000), [0x00, 0x00, 0x10, 0x32, 0x04]);
        for hz in [1_810_000, 14_074_000, 50_313_000, 144_200_000, 432_100_000] {
            assert_eq!(bcd_freq(&freq_bcd(hz)), Some(hz));
        }
        assert_eq!(bcd_freq(&[0x0A, 0, 0, 0, 0]), None);
        assert_eq!(bcd_freq(&[0, 0, 0]), None);
    }

    #[test]
    fn messages_for_the_radio() {
        assert_eq!(frame(IC705, READ_FREQ, &[]), [0xFE, 0xFE, 0xA4, 0xE0, 0x03, 0xFD]);
        let mut set = vec![0xFE, 0xFE, 0xA4, 0xE0, 0x05];
        set.extend(freq_bcd(14_285_000));
        set.push(0xFD);
        assert_eq!(frame(IC705, SET_FREQ, &freq_bcd(14_285_000)), set);
        assert_eq!(frame(IC705, PTT[0], &[PTT[1], 0x01]), [0xFE, 0xFE, 0xA4, 0xE0, 0x1C, 0x00, 0x01, 0xFD]);
    }

    #[test]
    fn what_comes_back_is_sorted_out_and_a_part_one_kept() {
        // A frequency answer, the radio's own news of a mode change (to 00, everyone), a pairing reply, then half a message.
        let mut buf = vec![0xFE, 0xFE, 0xE0, 0xA4, 0x03, 0x00, 0x40, 0x07, 0x14, 0x00, 0xFD];
        buf.extend([0xFE, 0xFE, 0x00, 0xA4, 0x01, 0x03, 0x01, 0xFD]);
        buf.extend([0xFE, 0xF1, 0x00, 0x64, 0xFD]);
        buf.extend([0x55, 0xFE, 0xFE, 0xE0, 0xA4, 0x04]);
        let (frames, pairing) = take_frames(&mut buf);
        assert_eq!(frames.len(), 2);
        assert_eq!((frames[0].to, frames[0].from, frames[0].cmd), (0xE0, 0xA4, 0x03));
        assert_eq!(bcd_freq(&frames[0].data), Some(14_074_000));
        assert_eq!((frames[1].to, frames[1].cmd, frames[1].data.as_slice()), (0x00, 0x01, &[0x03, 0x01][..]));
        assert_eq!(pairing, [(0x64, vec![])]);
        assert_eq!(buf, [0xFE, 0xFE, 0xE0, 0xA4, 0x04], "the part message waits for the rest");
        buf.extend([0x01, 0x02, 0xFD]);
        let (frames, _) = take_frames(&mut buf);
        assert_eq!((frames[0].cmd, frames[0].data.as_slice()), (0x04, &[0x01, 0x02][..]));
        assert!(buf.is_empty());
    }

    #[test]
    fn modes_both_ways() {
        assert_eq!(mode_name(0x01, false), Some("USB"));
        assert_eq!(mode_name(0x01, true), Some("PKTUSB"));
        assert_eq!(mode_name(0x03, true), Some("CW"));
        assert_eq!(mode_name(0x17, false), Some("DV"));
        assert_eq!(mode_name(0x99, false), None);
        for m in ["LSB", "USB", "AM", "CW", "RTTY", "FM", "PKTUSB", "DV"] {
            let (code, data) = mode_code(m).unwrap();
            assert_eq!(mode_name(code, data), Some(m));
        }
        // As the rest of QSOXchange reads a radio's modes.
        assert_eq!(crate::rig::contest_mode(mode_name(0x01, true).unwrap()), Some("DG"));
        assert_eq!(crate::rig::contest_mode(mode_name(0x03, false).unwrap()), Some("CW"));
        assert_eq!(crate::rig::contest_mode(mode_name(0x00, false).unwrap()), Some("PH"));
    }

    #[test]
    fn pairing_messages_as_the_radio_takes_them() {
        let [id, name, token] = pairing("56A56730-E8BC-4900-81B6-EF33E973842B", "QSOXchange");
        assert_eq!(id.len(), 41, "36 characters of ID: shorter, and the radio doesn't answer the name");
        assert_eq!(&id[..4], &[0xFE, 0xF1, 0x00, 0x61]);
        assert_eq!(&id[4..40], b"56A56730-E8BC-4900-81B6-EF33E973842B");
        assert_eq!(name.len(), 21, "the name exactly 16 characters");
        assert_eq!(&name[4..20], b"QSOXchange      ");
        assert_eq!(token, [0xFE, 0xF1, 0x00, 0x63, 0xEE, 0x39, 0x09, 0x10, 0xFD]);
    }

    #[test]
    fn cw_speed_and_pieces() {
        assert_eq!(wpm_level(6), 0);
        assert_eq!(wpm_level(48), 255);
        assert_eq!(wpm_level(27), 127);
        assert_eq!(level_bcd(127), [0x01, 0x27]);
        assert_eq!(level_bcd(255), [0x02, 0x55]);
        let pieces = cw_pieces("cq pota de vk2yi/p vk2yi/p k {exch} 5nn tu 73 qrz?");
        assert!(pieces.iter().all(|p| p.len() <= 30));
        assert_eq!(pieces.concat(), b"CQ POTA DE VK2YI/P VK2YI/P K  EXCH  5NN TU 73 QRZ?".to_vec());
    }
}
