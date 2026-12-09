#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod net;
mod steam;

fn main() {
    let steam = steam::Steam::init();
    let net = net::Net::new(steam.0.as_ref());
    tauri::Builder::default()
        .manage(steam)
        .manage(net)
        .invoke_handler(tauri::generate_handler![
            steam::steam_name,
            steam::unlock_achievement,
            net::net_host,
            net::net_join,
            net::net_leave,
            net::net_send,
            net::net_poll,
            net::net_invite,
            net::net_friend_games,
            net::net_public_games
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Driftbound");
}
