//! The files the park programs take after an activation.
//!
//! - POTA: one ADIF file for each park and UTC day, named `CALL@PARK-YYYYMMDD.adi`, with the park in each
//!   contact's MY_SIG_INFO. An n-fer (several parks at once) gets a file for each park, with the same contacts.
//!   See https://docs.pota.app/docs/activator_reference/ADIF_for_POTA_reference.html
//! - WWFF (VKFF in Australia): one file for each reference, for the whole activation, named
//!   `CALL@REFERENCE YYYYMMDD.adi` (the first day, a hyphen for any / in the call), with MY_SIG WWFF.
//!   See https://wwff.co/rules-faq/confirming-and-sending-log/
//! - SiOTA (Silos on the Air): one file for each silo, for the whole activation (its three contacts can be made
//!   over several), named as WWFF's are, with MY_SIG SIOTA. See https://www.silosontheair.com/rules.html
//!
//! Dupes are left out. A park-to-park contact carries only the other station's reference of the same program.

use super::adif;
use crate::contest::engine::QsoResult;
use crate::contest::{ContestDef, rules};
use crate::dxcc::Cty;
use crate::model::{LogSetup, Qso};
use std::collections::BTreeMap;

/// One file to upload: its name, the ADIF, and its program, reference, first UTC day and number of contacts.
#[derive(Debug, Clone, PartialEq)]
pub struct PotaFile {
    pub name: String,
    pub text: String,
    /// "POTA", "WWFF" or "SIOTA".
    pub program: &'static str,
    pub park: String,
    /// The UTC day, YYYY-MM-DD (the first, for WWFF).
    pub day: String,
    pub contacts: usize,
}

/// The files for the contacts in `qsos` (with their `results`, to leave the dupes out).
pub fn files(def: &ContestDef, setup: &LogSetup, qsos: &[Qso], results: &[QsoResult], cty: &Cty, version: &str) -> Vec<PotaFile> {
    // Each file's contacts: POTA by park and UTC day, WWFF and SiOTA by reference alone.
    let mut groups: BTreeMap<(&'static str, String, String), Vec<Qso>> = BTreeMap::new();
    for (i, q) in qsos.iter().enumerate() {
        if results.get(i).is_some_and(|r| r.dupe) {
            continue;
        }
        let theirs = rules::park_refs(&q.rcvd_exch).unwrap_or_default();
        for park in rules::park_refs(&q.sent_exch).unwrap_or_default() {
            // AUSParks' upload file is to come, once its format is published.
            if rules::is_ausparks(&park) {
                continue;
            }
            let program = rules::park_program(&park);
            let mut one = q.clone();
            // Just this reference, so the file's MY_SIG_INFO is it, and the other station's of the same program.
            one.sent_exch = park.clone();
            one.rcvd_exch = theirs.iter().filter(|p| rules::park_program(p) == program).cloned().collect::<Vec<_>>().join(",");
            let day = if program == "POTA" { q.time.format("%Y%m%d").to_string() } else { String::new() };
            groups.entry((program, park, day)).or_default().push(one);
        }
    }
    let call = setup.station.callsign.trim().to_ascii_uppercase();
    groups
        .into_iter()
        .map(|((program, park, _), mut list)| {
            list.sort_by_key(|q| (q.time, q.id));
            let day = list[0].time.format("%Y%m%d").to_string();
            // A ZLOTA place's or a bunker's reference has a slash (ZLH/BP-029), which can't be in a file name either.
            let file_park = park.replace(['/', '\\'], "_");
            let name = if program != "POTA" {
                format!("{}@{file_park} {day}.adi", call.replace(['/', '\\'], "-"))
            } else {
                // "/" can't be in a file name: VK2YI/P becomes VK2YI_P.
                format!("{}@{park}-{day}.adi", call.replace(['/', '\\'], "_"))
            };
            PotaFile {
                name,
                text: adif::render(def, setup, &list, cty, version),
                program,
                day: format!("{}-{}-{}", &day[..4], &day[4..6], &day[6..]),
                park,
                contacts: list.len(),
            }
        })
        .collect()
}
