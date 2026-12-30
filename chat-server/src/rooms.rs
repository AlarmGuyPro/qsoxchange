//! The chat's rooms: the four everyone has (General, DX, HF, VHF/UHF), and the ones stations make. A station's
//! room is open to all, or locked: then only its members (the owner, and whoever the owner invites) see it and
//! what's said in it. The owner (or an operator) can lock or unlock it, invite and remove members, and delete it.
//! Stations' rooms are kept in `rooms.json` in the data folder, so they're there after a restart.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// The rooms everyone has, as (id, name).
pub const BUILT_IN: &[(&str, &str)] = &[("general", "General"), ("dx", "DX"), ("hf", "HF"), ("vhf", "VHF/UHF")];
/// Rooms stations may make, in all, and each.
pub const MAX_ROOMS: usize = 40;
pub const MAX_OWNED: usize = 3;
/// A room's name: 2 to 30 characters.
const NAME_LEN: std::ops::RangeInclusive<usize> = 2..=30;
/// Members of a locked room, the owner included.
pub const MAX_MEMBERS: usize = 50;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomDef {
    pub id: String,
    pub name: String,
    /// The station that made it; none for the built-in rooms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default)]
    pub locked: bool,
    /// Who may see a locked room (the owner too).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub members: BTreeSet<String>,
}

/// A room as a station sees it. The members are shown only to those who can see the room.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoomView {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Rooms {
    list: Vec<RoomDef>,
    next: u64,
}

impl Default for Rooms {
    fn default() -> Self {
        Rooms {
            list: BUILT_IN
                .iter()
                .map(|&(id, name)| RoomDef { id: id.into(), name: name.into(), owner: None, locked: false, members: BTreeSet::new() })
                .collect(),
            next: 1,
        }
    }
}

impl Rooms {
    /// The built-in rooms and the stations' rooms kept in `path` (none if it isn't there).
    pub fn load(path: &Path) -> std::io::Result<Rooms> {
        let mut rooms = Rooms::default();
        let saved: Vec<RoomDef> = match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{}: {e}", path.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        for r in saved {
            if r.owner.is_none() || rooms.get(&r.id).is_some() {
                continue;
            }
            if let Some(n) = r.id.strip_prefix('r').and_then(|n| n.parse::<u64>().ok()) {
                rooms.next = rooms.next.max(n + 1);
            }
            rooms.list.push(r);
        }
        Ok(rooms)
    }

    /// Keep the stations' rooms in `path`.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let own: Vec<&RoomDef> = self.list.iter().filter(|r| r.owner.is_some()).collect();
        let bytes = serde_json::to_vec_pretty(&own).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, path)
    }

    pub fn get(&self, id: &str) -> Option<&RoomDef> {
        self.list.iter().find(|r| r.id == id)
    }

    /// Whether `call` may see room `id` and what's said in it (and so say something there).
    pub fn can_see(&self, id: &str, call: &str) -> bool {
        self.get(id).is_some_and(|r| !r.locked || r.members.contains(call))
    }

    /// Who hears what's said in room `id`: everyone (None), or a locked room's members.
    pub fn audience(&self, id: &str) -> Option<BTreeSet<String>> {
        self.get(id).filter(|r| r.locked).map(|r| r.members.clone())
    }

    /// The rooms `call` can see, the built-in ones first.
    pub fn visible_to(&self, call: &str) -> Vec<RoomView> {
        self.list
            .iter()
            .filter(|r| !r.locked || r.members.contains(call))
            .map(|r| RoomView {
                id: r.id.clone(),
                name: r.name.clone(),
                owner: r.owner.clone(),
                locked: r.locked,
                members: if r.owner.is_some() { r.members.iter().cloned().collect() } else { Vec::new() },
            })
            .collect()
    }

    fn own<'a>(&'a mut self, id: &str, by: &str, admin: bool) -> Result<&'a mut RoomDef, String> {
        let r = self.list.iter_mut().find(|r| r.id == id).ok_or("There's no such room")?;
        match &r.owner {
            None => Err("The chat's own rooms can't be changed".into()),
            Some(o) if o != by && !admin => Err(format!("Only {o}, who made {}, can change it", r.name)),
            Some(_) => Ok(r),
        }
    }

    /// Make a room for `owner`, open or locked. Its id.
    pub fn create(&mut self, owner: &str, name: &str, locked: bool) -> Result<String, String> {
        // As a message's text is cleaned: no control characters, and none of the invisible ones (direction overrides,
        // zero-width spaces) that would make a room's name show as something it isn't.
        let name: String = name
            .chars()
            .filter(|c| !c.is_control() && !crate::is_format(*c))
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !NAME_LEN.contains(&name.chars().count()) {
            return Err("A room's name is 2 to 30 characters".into());
        }
        if self.list.iter().any(|r| r.name.eq_ignore_ascii_case(&name)) {
            return Err(format!("There's already a room called {name}"));
        }
        if self.list.iter().filter(|r| r.owner.is_some()).count() >= MAX_ROOMS {
            return Err("The chat has as many rooms as it can take: delete one first".into());
        }
        if self.list.iter().filter(|r| r.owner.as_deref() == Some(owner)).count() >= MAX_OWNED {
            return Err(format!("You can have {MAX_OWNED} rooms at once: delete one first"));
        }
        let id = format!("r{}", self.next);
        self.next += 1;
        self.list.push(RoomDef { id: id.clone(), name, owner: Some(owner.into()), locked, members: [owner.to_string()].into() });
        Ok(id)
    }

    pub fn set_locked(&mut self, by: &str, id: &str, locked: bool, admin: bool) -> Result<(), String> {
        let r = self.own(id, by, admin)?;
        r.locked = locked;
        if let Some(o) = r.owner.clone() {
            r.members.insert(o);
        }
        Ok(())
    }

    pub fn invite(&mut self, by: &str, id: &str, call: &str, admin: bool) -> Result<(), String> {
        let r = self.own(id, by, admin)?;
        if r.members.len() >= MAX_MEMBERS && !r.members.contains(call) {
            return Err(format!("{} has as many members as it can take", r.name));
        }
        r.members.insert(call.into());
        Ok(())
    }

    /// Take `call` out of a room: the owner removing a member, or a member leaving.
    pub fn remove_member(&mut self, by: &str, id: &str, call: &str, admin: bool) -> Result<(), String> {
        if by != call {
            self.own(id, by, admin)?;
        }
        let r = self.list.iter_mut().find(|r| r.id == id).ok_or("There's no such room")?;
        if r.owner.as_deref() == Some(call) {
            return Err("The owner can't leave their own room: delete it instead".into());
        }
        r.members.remove(call);
        Ok(())
    }

    pub fn delete(&mut self, by: &str, id: &str, admin: bool) -> Result<String, String> {
        let name = self.own(id, by, admin)?.name.clone();
        self.list.retain(|r| r.id != id);
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_room_is_for_its_members() {
        let mut rooms = Rooms::default();
        let id = rooms.create("VK2YI", "  Field   day ", true).unwrap();
        assert_eq!(rooms.get(&id).unwrap().name, "Field day");
        assert!(rooms.can_see(&id, "VK2YI") && !rooms.can_see(&id, "VK3IK"));
        assert_eq!(rooms.audience(&id).unwrap(), BTreeSet::from(["VK2YI".to_string()]));
        assert!(!rooms.visible_to("VK3IK").iter().any(|r| r.id == id));
        // Only the owner (or an operator) invites.
        assert!(rooms.invite("VK3IK", &id, "VK3IK", false).is_err());
        rooms.invite("VK2YI", &id, "VK3IK", false).unwrap();
        assert!(rooms.can_see(&id, "VK3IK"));
        // A member leaves; the owner can't.
        rooms.remove_member("VK3IK", &id, "VK3IK", false).unwrap();
        assert!(!rooms.can_see(&id, "VK3IK"));
        assert!(rooms.remove_member("VK2YI", &id, "VK2YI", false).is_err());
        // Unlocked: everyone sees it.
        rooms.set_locked("VK2YI", &id, false, false).unwrap();
        assert!(rooms.can_see(&id, "VK5IR") && rooms.audience(&id).is_none());
        // The chat's own rooms can't be changed or deleted.
        assert!(rooms.delete("VK2YI", "general", true).is_err());
        assert_eq!(rooms.delete("VK5IR", &id, true).unwrap(), "Field day", "an operator can");
        assert!(rooms.get(&id).is_none());
    }

    #[test]
    fn rooms_have_limits() {
        let mut rooms = Rooms::default();
        assert!(rooms.create("VK2YI", "x", false).is_err(), "too short");
        assert!(rooms.create("VK2YI", "general", false).is_err(), "a name already used");
        for n in 0..MAX_OWNED {
            rooms.create("VK2YI", &format!("Room {n}"), false).unwrap();
        }
        assert!(rooms.create("VK2YI", "One more", false).unwrap_err().contains("3 rooms"));
    }

    #[test]
    fn stations_rooms_are_kept() {
        let dir = std::env::temp_dir().join(format!("qsox-rooms-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rooms.json");
        let mut rooms = Rooms::default();
        let id = rooms.create("VK2YI", "Club net", true).unwrap();
        rooms.invite("VK2YI", &id, "VK3IK", false).unwrap();
        rooms.save(&path).unwrap();
        let again = Rooms::load(&path).unwrap();
        assert!(again.can_see(&id, "VK3IK") && !again.can_see(&id, "VK5IR"));
        assert_eq!(again.visible_to("VK5IR").len(), BUILT_IN.len());
        // A new room doesn't take an id already used.
        let mut again = again;
        assert_ne!(again.create("VK2YI", "Second", false).unwrap(), id);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_room_s_name_has_no_hidden_characters() {
        let mut rooms = Rooms::default();
        // "Field day" with a right-to-left override and a zero-width space hidden in it.
        let id = rooms.create("VK2YI", "Field\u{202E} day\u{200B}", false).unwrap();
        assert_eq!(rooms.get(&id).unwrap().name, "Field day");
        assert!(rooms.create("VK2YI", "\u{202E}\u{200B}x", false).is_err(), "too short once they're gone");
    }
}
