# Driftbound (desktop)

Tauri 2 + steamworks-rs.

## Setup
1. Install Rust, Node.js and the Tauri prerequisites: https://tauri.app/start/prerequisites/
2. `npm install`
3. Start Steam and sign in.
4. `npm run dev`

## Release
`npm run steam-dist` puts the program and the Steam library in `dist-steam/`.
Upload that folder as your Steam depot. Build on each operating system you ship.
On Windows, players need the WebView2 runtime (preinstalled on current Windows).

## Before publishing
- Set your App ID in `src-tauri/src/steam.rs` (480 is the test app).
- Change `identifier` in `src-tauri/tauri.conf.json`.
- Create achievements `FIRST_TOOL`, `SHARK_REPELLED`, `RESCUED` in Steamworks
  and publish the changes. They do not unlock under app 480.
- Replace the placeholder icon: `npx tauri icon your-icon.png`
- Keep `src/three.LICENSE.txt` with the game (MIT licence).

## Limits
- The Steam overlay often does not draw over webview apps. Test it early.
- LAN code play uses WebRTC, which Linux WebKitGTK builds usually lack.
  Steam play does not use WebRTC.

## Playing over Steam
Two players, two computers, two Steam accounts.
1. Both start Steam and the game.
2. Host: **Host Steam game**, choose who can join, **Create lobby**.
3. Guest: **Join Steam game**, then one of:
   - enter the host's join code ("Anyone with the code" or "Public"),
   - pick a friend, or
   - pick a game from the public list.

Friends-only lobbies have no code. "Anyone with the code" lobbies are not shown
in this game's browser, but treat them as unlisted rather than secret.
A host cannot kick a player; quit to the title screen to close the lobby.

Code: `src-tauri/src/net.rs`. Invites that *launch* the game need your own App ID.

sudo apt install libwebkit2gtk-4.1-dev \
  build-essential \
    curl \
      wget \
        file \
          libxdo-dev \
            libssl-dev \
              libayatana-appindicator3-dev \
                librsvg2-dev