use std::{collections::HashMap, env, fs, io, path::PathBuf};

use super::Row;

#[derive(Clone, Default)]
pub struct Preferences {
    pub favorite: Option<String>,
    pub locked: Vec<String>,
    pub order: Vec<String>,
}

fn path() -> Option<PathBuf> {
    let root = env::var_os("LOCALAPPDATA").filter(|p| !p.is_empty())?;
    Some(PathBuf::from(root).join("Batterino").join("device-order.txt"))
}

impl Preferences {
    pub fn load() -> Self {
        let mut prefs = Self::default();
        let Some(text) = path().and_then(|p| fs::read_to_string(p).ok()) else {
            return prefs;
        };
        for line in text.lines() {
            let Some((kind, name)) = line.split_once('\t') else { continue };
            if name.is_empty() { continue; }
            match kind {
                "favorite" => prefs.favorite = Some(name.to_owned()),
                "locked" if !prefs.locked.iter().any(|entry| entry == name) =>
                    prefs.locked.push(name.to_owned()),
                "order" if !prefs.order.iter().any(|entry| entry == name) =>
                    prefs.order.push(name.to_owned()),
                _ => {}
            }
        }
        prefs
    }

    pub fn save(&self) -> io::Result<()> {
        let file = path().ok_or_else(|| io::Error::other("Local app data is unavailable"))?;
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut text = String::new();
        for (kind, names) in [
            ("favorite", self.favorite.as_slice()),
            ("locked", self.locked.as_slice()),
            ("order", self.order.as_slice()),
        ] {
            for name in names {
                if !name.contains(['\n', '\r']) {
                    text.push_str(kind);
                    text.push('\t');
                    text.push_str(name);
                    text.push('\n');
                }
            }
        }
        let temp = file.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, text)?;
        if let Err(error) = fs::rename(&temp, file) {
            let _ = fs::remove_file(temp);
            return Err(error);
        }
        Ok(())
    }

    pub fn arrange(&self, rows: &mut [Row]) {
        let rank: HashMap<_, _> = self.order.iter().enumerate()
            .map(|(i, name)| (name.as_str(), i)).collect();
        rows.sort_by_key(|row| {
            let name = row.0.as_str();
            rank.get(name).copied().unwrap_or(usize::MAX)
        });
    }

    pub fn move_device(&mut self, current: &[Row], from: &str, to: &str) -> bool {
        if from == to { return false; }
        let movable: Vec<usize> = current.iter().enumerate().filter_map(|(i, row)| {
            (!self.locked.contains(&row.0)).then_some(i)
        }).collect();
        let Some(from_index) = movable.iter().position(|&i| current[i].0 == from) else { return false };
        let Some(to_index) = movable.iter().position(|&i| current[i].0 == to) else { return false };
        let mut names: Vec<_> = movable.iter().map(|&i| current[i].0.clone()).collect();
        let moved = names.remove(from_index);
        names.insert(to_index, moved);
        let mut ordered: Vec<_> = current.iter().map(|row| row.0.clone()).collect();
        for (&slot, name) in movable.iter().zip(names) {
            ordered[slot] = name;
        }

        // Reorder only the visible subset. Preserve saved places for devices
        // that are disconnected or hidden at the moment.
        for row in current {
            if !self.order.contains(&row.0) {
                self.order.push(row.0.clone());
            }
        }
        let mut names = ordered.into_iter();
        for slot in &mut self.order {
            if current.iter().any(|row| row.0 == *slot) {
                *slot = names.next().unwrap();
            }
        }
        true
    }
}

#[test]
fn drag_reorders_unlocked_devices_and_keeps_locked_slots() {
    let mut prefs = Preferences {
        favorite: Some("Mouse".into()),
        locked: vec!["Keyboard".into()],
        order: vec!["Mouse".into(), "Keyboard".into(), "Headset".into(), "Offline device".into()],
    };
    let mut rows = ["Mouse", "Keyboard", "Headset"].map(|name| (name.into(), String::new(), Some(50), "device"));
    assert!(!prefs.move_device(&rows, "Keyboard", "Mouse"));
    assert!(!prefs.move_device(&rows, "Mouse", "Keyboard"));
    assert!(prefs.move_device(&rows, "Mouse", "Headset"));
    prefs.arrange(&mut rows);
    assert_eq!(rows.each_ref().map(|row| row.0.as_str()), ["Headset", "Keyboard", "Mouse"]);
    assert_eq!(prefs.favorite.as_deref(), Some("Mouse"));
    assert_eq!(prefs.order.last().map(String::as_str), Some("Offline device"));
}
