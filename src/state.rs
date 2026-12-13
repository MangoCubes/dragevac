pub mod data;
use std::{fs, path::PathBuf};

use gtk4::gio::{File, prelude::FileExt};
use serde::{Deserialize, Serialize};

pub use crate::state::data::ItemData;
use crate::{debug, error};

/// Single item dragged into the list
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct DropItem {
    pub display_name: String,
    pub item: ItemData,
}
impl DropItem {
    pub fn new(file: &File) -> DropItem {
        let uri = file.uri().to_string();
        let name = file
            .basename()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| uri.clone());
        DropItem {
            display_name: name,
            item: if file.path().map_or(false, |p| p.is_dir()) {
                ItemData::Dir(uri)
            } else {
                ItemData::File(uri)
            },
        }
    }
}

#[derive(Clone)]
pub enum StateLocation {
    Directory(PathBuf),
    Free(Option<PathBuf>),
}

impl StateLocation {
    fn get_save_location(&self) -> Option<PathBuf> {
        match self {
            StateLocation::Directory(_) => None,
            StateLocation::Free(path) => path.clone(),
        }
    }
    pub fn load_state(&self) -> Vec<DropItem> {
        let Some(p) = self.get_save_location() else {
            return vec![];
        };
        if fs::exists(&p).expect(&format!(
            "Failed to check if file at {:?} exists.",
            p.to_str()
        )) {
            debug!("Loading state from file {:?}.", p);
            match fs::read_to_string(p) {
                Ok(s) => match serde_json::from_str::<Vec<DropItem>>(&s) {
                    Ok(c) => c,
                    Err(e) => panic!("Failed to parse state file: {}", e.to_string()),
                },
                Err(e) => panic!("Failed to read state file: {}", e.to_string()),
            }
        } else {
            debug!("State file does not exist. Initialising with empty state.");
            vec![]
        }
    }
    pub fn write_state(&self, state: &[DropItem]) {
        let Some(p) = self.get_save_location() else {
            return;
        };

        if let Some(parent) = p.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                error!("Failed to create state directory: {}", e);
                return;
            }
        }

        match serde_json::to_string_pretty(state) {
            Ok(json) => {
                if let Err(e) = fs::write(&p, json) {
                    error!("Failed to write state file: {}", e);
                } else {
                    debug!("State written to {:?}", p);
                }
            }
            Err(e) => error!("Failed to serialize state: {}", e),
        }
    }
}
