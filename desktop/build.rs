fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "telegram_app_credentials",
                "telegram_begin_login",
                "telegram_submit_code",
                "telegram_submit_password",
                "telegram_poll",
                "telegram_load_account",
                "telegram_chat_previews",
                "telegram_messages",
                "telegram_send_message",
                "telegram_set_draft",
                "telegram_updates",
                "telegram_file",
                "telegram_send_media",
                "telegram_keep",
                "telegram_open_secret",
                "telegram_presence",
                "telegram_mark_read",
                "telegram_logout",
                "telegram_restore",
            ]),
        ),
    )
    .expect("failed to run tauri-build");
}
