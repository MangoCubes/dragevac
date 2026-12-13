use std::{fs, path::Path};

use gtk4::gio::{File, prelude::FileExt};

use crate::state::{DropItem, ItemData};

pub fn list_dir(dir: &Path) -> Result<Vec<DropItem>, String> {
    match fs::read_dir(dir) {
        Err(e) => Err(format!("Failed to read directory {:?}: {}", dir, e)),
        Ok(entries) => {
            let mut items: Vec<DropItem> = entries
                .flatten()
                .filter_map(|entry| {
                    let path = fs::canonicalize(&entry.path()).ok()?;
                    let file = File::for_path(&path);
                    let uri = file.uri().to_string();
                    let name = file
                        .basename()
                        .map(|b| b.display().to_string())
                        .unwrap_or_else(|| uri.clone());
                    Some(DropItem {
                        display_name: name,
                        item: if path.is_dir() {
                            ItemData::Dir(uri)
                        } else {
                            ItemData::File(uri)
                        },
                    })
                })
                .collect();
            items.sort_by(|a, b| {
                b.item
                    .is_dir()
                    .cmp(&a.item.is_dir())
                    .then_with(|| a.display_name.cmp(&b.display_name))
            });
            Ok(items)
        }
    }
}
