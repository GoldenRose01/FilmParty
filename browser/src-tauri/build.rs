fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "room_create",
            "room_join",
            "room_leave",
            "navigate",
            "content_back",
            "content_forward",
            "content_reload",
            "page_event",
            "room_status",
            "invite_link",
        ]),
    ))
    .expect("errore nella build di Tauri");
}
