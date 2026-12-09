//! Two-player sessions: a Steam lobby for finding each other and
//! Steam Networking Messages (relayed by Valve) for the game data.

use crate::steam::{Steam, APP_ID};
use serde::Serialize;
use std::sync::{Arc, Mutex, MutexGuard};
use steamworks::{
    networking_types::{NetworkingIdentity, SendFlags},
    CallbackHandle, Client, DistanceFilter, FriendFlags, GameLobbyJoinRequested, LobbyId, LobbyKey,
    LobbyListFilter, LobbyType, SteamId, StringFilter, StringFilterKind,
};
use tauri::State;

const CHANNEL: u32 = 0;
const GAME: &str = "driftbound-1"; // bump when the message format changes

#[derive(Default)]
pub struct Session {
    lobby: Option<LobbyId>,
    peer: Option<SteamId>,
    /// Raised on every leave, so late lobby callbacks can be ignored.
    generation: u64,
    events: Vec<Event>,
}

#[derive(Serialize, Clone)]
pub struct Event {
    kind: &'static str,
    detail: String,
}

fn event(kind: &'static str, detail: impl Into<String>) -> Event {
    Event { kind, detail: detail.into() }
}

#[derive(Default)]
pub struct Net {
    session: Arc<Mutex<Session>>,
    _callbacks: Vec<CallbackHandle>,
}

fn lock(session: &Mutex<Session>) -> MutexGuard<'_, Session> {
    session.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Net {
    pub fn new(client: Option<&Client>) -> Self {
        let mut net = Net::default();
        let Some(client) = client else { return net };
        client.networking_utils().init_relay_network_access();

        // Only accept connections from people in our lobby.
        let session = net.session.clone();
        let handle = client.clone();
        client.networking_messages().session_request_callback(move |request| {
            let matchmaking = handle.matchmaking();
            let lobby = lock(&session).lobby;
            let from = request.remote().steam_id();
            match (lobby, from) {
                (Some(lobby), Some(id)) if matchmaking.lobby_members(lobby).contains(&id) => {
                    request.accept();
                }
                _ => request.reject(),
            }
        });

        let session = net.session.clone();
        client.networking_messages().session_failed_callback(move |_| {
            let mut s = lock(&session);
            if s.peer.is_some() {
                s.events.push(event("left", "Steam connection failed."));
            }
        });

        // "Join game" or an accepted invite while the game is running.
        let session = net.session.clone();
        net._callbacks.push(client.register_callback(move |join: GameLobbyJoinRequested| {
            let id = join.lobby_steam_id.raw().to_string();
            lock(&session).events.push(event("invite", id));
        }));

        // Steam passes "+connect_lobby <id>" when an invite launches the game.
        let mut args = std::env::args();
        if args.any(|a| a == "+connect_lobby") {
            if let Some(id) = args.next() {
                lock(&net.session).events.push(event("invite", id));
            }
        }
        net
    }
}

fn client<'a>(steam: &'a State<'_, Steam>) -> Result<&'a Client, String> {
    steam.0.as_ref().ok_or_else(|| "Steam is not running".to_string())
}

fn leave(client: &Client, session: &mut Session) {
    if let Some(peer) = session.peer.take() {
        let _ = client.networking_messages().send_message_to_user(
            NetworkingIdentity::new_steam_id(peer),
            SendFlags::RELIABLE,
            br#"{"bye":1}"#,
            CHANNEL,
        );
    }
    if let Some(lobby) = session.lobby.take() {
        client.matchmaking().leave_lobby(lobby);
    }
    session.generation += 1;
    session.events.clear();
    // Drop anything left over from the previous session.
    while !client.networking_messages().receive_messages_on_channel(CHANNEL, 64).is_empty() {}
}

#[tauri::command]
pub fn net_leave(steam: State<'_, Steam>, net: State<'_, Net>) -> Result<(), String> {
    leave(client(&steam)?, &mut lock(&net.session));
    Ok(())
}

#[tauri::command]
pub fn net_host(
    steam: State<'_, Steam>,
    net: State<'_, Net>,
    visibility: String,
) -> Result<(), String> {
    let client = client(&steam)?;
    // "code": joinable by anyone holding the lobby id, hidden from friends.
    // "public": also listed in the in-game browser.
    let (kind, listed) = match visibility.as_str() {
        "friends" => (LobbyType::FriendsOnly, "0"),
        "code" => (LobbyType::Invisible, "0"),
        "public" => (LobbyType::Public, "1"),
        _ => return Err("unknown visibility".into()),
    };
    let name = client.friends().name();
    let generation = {
        let mut s = lock(&net.session);
        leave(client, &mut s);
        s.generation
    };
    let session = net.session.clone();
    let handle = client.clone();
    client.matchmaking().create_lobby(kind, 2, move |result| {
            let matchmaking = handle.matchmaking();
        let mut s = lock(&session);
        match result {
            Ok(lobby) if s.generation == generation => {
                matchmaking.set_lobby_data(lobby, "game", GAME);
                matchmaking.set_lobby_data(lobby, "listed", listed);
                matchmaking.set_lobby_data(lobby, "host", &name);
                s.lobby = Some(lobby);
                s.events.push(event("hosting", lobby.raw().to_string()));
            }
            Ok(lobby) => matchmaking.leave_lobby(lobby),
            Err(error) => s.events.push(event("error", format!("Could not create lobby: {error}"))),
        }
    });
    Ok(())
}

#[tauri::command]
pub fn net_join(steam: State<'_, Steam>, net: State<'_, Net>, lobby: String) -> Result<(), String> {
    let client = client(&steam)?;
    let id = LobbyId::from_raw(lobby.parse().map_err(|_| "bad lobby id")?);
    let generation = {
        let mut s = lock(&net.session);
        leave(client, &mut s);
        s.generation
    };
    let session = net.session.clone();
    let handle = client.clone();
    let me = client.user().steam_id();
    client.matchmaking().join_lobby(id, move |result| {
            let matchmaking = handle.matchmaking();
        let mut s = lock(&session);
        let Ok(lobby) = result else {
            s.events.push(event("error", "Could not join. The game may be full or closed."));
            return;
        };
        let owner = matchmaking.lobby_owner(lobby);
        if s.generation != generation {
            matchmaking.leave_lobby(lobby);
        } else if owner == me || matchmaking.lobby_data(lobby, "game").as_deref() != Some(GAME) {
            matchmaking.leave_lobby(lobby);
            s.events.push(event("error", "That lobby is not a compatible game."));
        } else {
            s.lobby = Some(lobby);
            s.peer = Some(owner);
            s.events.push(event("joined", ""));
        }
    });
    Ok(())
}

#[derive(Serialize)]
pub struct FriendGame {
    name: String,
    lobby: String,
}

/// Friends currently in a lobby for this app. Works without the overlay.
#[tauri::command]
pub fn net_friend_games(steam: State<'_, Steam>) -> Result<Vec<FriendGame>, String> {
    let client = client(&steam)?;
    Ok(client
        .friends()
        .get_friends(FriendFlags::IMMEDIATE)
        .into_iter()
        .filter_map(|friend| {
            let game = friend.game_played()?;
            (game.game.app_id().0 == APP_ID && game.lobby.raw() != 0).then(|| FriendGame {
                name: friend.name(),
                lobby: game.lobby.raw().to_string(),
            })
        })
        .collect())
}

#[derive(Serialize)]
struct PublicGame {
    name: String,
    lobby: String,
}

/// Asks Steam for open public games. The answer arrives as a "lobbies" event.
#[tauri::command]
pub fn net_public_games(steam: State<'_, Steam>, net: State<'_, Net>) -> Result<(), String> {
    let client = client(&steam)?;
    let matchmaking = client.matchmaking();
    matchmaking.set_lobby_list_filter(LobbyListFilter {
        string: Some(vec![
            StringFilter(LobbyKey::new("game"), GAME, StringFilterKind::Equal),
            StringFilter(LobbyKey::new("listed"), "1", StringFilterKind::Equal),
        ]),
        open_slots: Some(1),
        distance: Some(DistanceFilter::Worldwide),
        count: Some(20),
        ..Default::default()
    });
    let session = net.session.clone();
    let handle = client.clone();
    matchmaking.request_lobby_list(move |result| {
        let reply = match result {
            Ok(lobbies) => {
                let matchmaking = handle.matchmaking();
                let games: Vec<PublicGame> = lobbies
                    .into_iter()
                    .map(|lobby| PublicGame {
                        name: matchmaking
                            .lobby_data(lobby, "host")
                            .unwrap_or_else(|| "Unknown sailor".into()),
                        lobby: lobby.raw().to_string(),
                    })
                    .collect();
                event("lobbies", serde_json::to_string(&games).unwrap_or_else(|_| "[]".into()))
            }
            Err(error) => event("error", format!("Could not search for games: {error}")),
        };
        lock(&session).events.push(reply);
    });
    Ok(())
}

#[tauri::command]
pub fn net_invite(steam: State<'_, Steam>, net: State<'_, Net>) -> Result<(), String> {
    let client = client(&steam)?;
    let lobby = lock(&net.session).lobby.ok_or("No lobby yet")?;
    client.friends().activate_invite_dialog(lobby);
    Ok(())
}

#[tauri::command]
pub fn net_send(steam: State<'_, Steam>, net: State<'_, Net>, data: String) -> Result<(), String> {
    let client = client(&steam)?;
    let peer = lock(&net.session).peer.ok_or("Not connected")?;
    client
        .networking_messages()
        .send_message_to_user(
            NetworkingIdentity::new_steam_id(peer),
            SendFlags::RELIABLE_NO_NAGLE | SendFlags::AUTO_RESTART_BROKEN_SESSION,
            data.as_bytes(),
            CHANNEL,
        )
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct Poll {
    events: Vec<Event>,
    messages: Vec<String>,
}

#[tauri::command]
pub fn net_poll(steam: State<'_, Steam>, net: State<'_, Net>) -> Result<Poll, String> {
    let client = client(&steam)?;
    let mut s = lock(&net.session);
    let mut messages = Vec::new();

    if let Some(lobby) = s.lobby {
        let members = client.matchmaking().lobby_members(lobby);
        for message in client.networking_messages().receive_messages_on_channel(CHANNEL, 64) {
            let Some(from) = message.identity_peer().steam_id() else { continue };
            // The host learns who the guest is from their first message.
            if s.peer.is_none() && members.contains(&from) {
                s.peer = Some(from);
            }
            if s.peer == Some(from) {
                messages.push(String::from_utf8_lossy(message.data()).into_owned());
            }
        }
        if s.peer.is_some_and(|peer| !members.contains(&peer)) {
            s.peer = None;
            s.events.push(event("left", "The other player left."));
        }
    }

    Ok(Poll { events: std::mem::take(&mut s.events), messages })
}
