use std::{fs, io::Error, os::unix::fs::symlink, path::Path};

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

pub fn copy_into(file: &File, dir: &Path) -> Result<File, String> {
    let Some(src) = file.path() else {
        return Err(format!("{} is not a local file.", file.uri()));
    };
    let Some(name) = src.file_name() else {
        return Err(format!("{:?} has no name??", src));
    };
    let dest = dir.join(name);
    if dest.exists() {
        return Err(format!("{:?} already exists.", dest));
    }
    if let Ok(d) = dir.canonicalize()
        && d.starts_with(&src)
    {
        return Err(format!("Can't copy {:?} into itself.", src));
    }
    copy_recursive(&src, &dest)
        .map(|_| File::for_path(&dest))
        .map_err(|e| format!("Failed to copy {:?}: {}", src, e))
}

fn copy_recursive(src: &Path, dest: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(src)?.file_type() {
        t if t.is_symlink() => symlink(fs::read_link(src)?, dest),
        t if t.is_dir() => {
            fs::create_dir(dest)?;
            fs::read_dir(src)?.try_for_each(|entry| {
                let entry = entry?;
                copy_recursive(&entry.path(), &dest.join(entry.file_name()))
            })
        }
        t if t.is_file() => fs::copy(src, dest).map(|_| ()),
        _ => Err(Error::other(format!(
            "{:?} is not a regular file, folder or symlink",
            src
        ))),
    }
}
