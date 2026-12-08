//! The tags a person gives photos, written into each photo's sidecar.

use tauri::AppHandle;

use crate::file_management::update_metadata_for_paths;
use crate::mods::worker_thread::on_worker_thread;

pub const COLOR_TAG_PREFIX: &str = "color:";
pub const USER_TAG_PREFIX: &str = "user:";

fn modify_tags_for_paths(
    paths: &[String],
    app_handle: &AppHandle,
    modify_fn: impl Fn(&mut Vec<String>) + Sync,
) -> Result<(), String> {
    update_metadata_for_paths(paths, app_handle, |metadata| {
        let mut tags = metadata.tags.take().unwrap_or_default();
        modify_fn(&mut tags);

        tags.sort_unstable();
        tags.dedup();

        if !tags.is_empty() {
            metadata.tags = Some(tags);
        }
    })
}

#[tauri::command]
pub async fn add_tag_for_paths(
    paths: Vec<String>,
    tag: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    on_worker_thread(move || {
        modify_tags_for_paths(&paths, &app_handle, |tags| {
            if !tags.contains(&tag) {
                tags.push(tag.clone());
            }
        })
    })
    .await
}

#[tauri::command]
pub async fn remove_tag_for_paths(
    paths: Vec<String>,
    tag: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    on_worker_thread(move || {
        modify_tags_for_paths(&paths, &app_handle, |tags| {
            tags.retain(|t| t != &tag);
        })
    })
    .await
}
