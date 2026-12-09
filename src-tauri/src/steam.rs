use std::{thread, time::Duration};
use steamworks::Client;

/// 480 is Valve's public test app (Spacewar). Replace it with your own App ID.
pub const APP_ID: u32 = 480;

pub struct Steam(pub Option<Client>);

impl Steam {
    pub fn init() -> Self {
        match Client::init_app(APP_ID) {
            Ok(client) => {
                let pump = client.clone();
                thread::spawn(move || loop {
                    pump.run_callbacks();
                    thread::sleep(Duration::from_millis(100));
                });
                Steam(Some(client))
            }
            Err(error) => {
                eprintln!("Steam unavailable, continuing without it: {error}");
                Steam(None)
            }
        }
    }
}

#[tauri::command]
pub fn steam_name(steam: tauri::State<'_, Steam>) -> Option<String> {
    steam.0.as_ref().map(|client| client.friends().name())
}

#[tauri::command]
pub fn unlock_achievement(steam: tauri::State<'_, Steam>, id: String) -> Result<(), String> {
    let client = steam.0.as_ref().ok_or("Steam is not running")?;
    let stats = client.user_stats();
    stats
        .achievement(&id)
        .set()
        .map_err(|_| format!("could not set achievement {id}"))?;
    stats.store_stats().map_err(|_| "could not store stats".to_string())
}
