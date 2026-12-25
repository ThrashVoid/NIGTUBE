 <p align="center">
  <img src="assets/nigtube-logo.png" width="88" alt="NIGTUBE logo" />
</p>

<h1 align="center">NIGTUBE</h1>

<p align="center">
  A native Windows music player for discovery, local playback, and the music you already love.
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#get-started">Get started</a> ·
  <a href="#privacy--security">Privacy &amp; security</a> ·
  <a href="SECURITY.md">Report a vulnerability</a>
</p>

<p align="center">
  <img src="assets/readme-preview.svg" width="100%" alt="Illustration of a dark NIGTUBE music library and player interface; this is artwork, not an application screenshot." />
</p>

> **In active development.** Build from source for now. There is no signed public release yet, and YouTube integrations can change when upstream services change.

NIGTUBE brings YouTube Music discovery, a local music library, downloads, lyrics, queue controls, and audio effects into one Rust desktop app.

## Features

**Discover and search.** Browse personalized YouTube Music Home shelves, search, and explore playlists using a connected Music browser session.

**Listen your way.** Play local audio or use YouTube's embedded player for online selections. If a recording does not allow embedding, NIGTUBE can fall back to native streaming when the stream is available.

**Keep the details close.** Manage a listening queue, recent plays, synchronized lyrics, and MP3 downloads. Windows media keys and taskbar controls use the same player.

**Shape native playback.** Choose an output device and adjust a 10-band equalizer and playback effects for local audio and native streaming.

Online playback and Music Home depend on YouTube services, account state, region, and network conditions. Some recordings disallow embedding, and autoplay may require a click inside the player. NIGTUBE's YouTube Music integration uses an unofficial protocol and may stop working without notice.

## Get started

### Requirements

- 64-bit Windows.
- Microsoft Edge WebView2 Runtime for embedded playback.
- Rust and Microsoft C++ Build Tools to build from source.
- A local Google OAuth client configuration to compile the desktop app. See [Google OAuth setup](#google-oauth-setup).

FFmpeg and Node.js are used by the existing download workflow where available. They are not required for ordinary playback.

### Build

1. Install [Rust](https://www.rust-lang.org/tools/install) and Microsoft C++ Build Tools.
2. Add your local `oauth-client.json` as described below.
3. In Developer PowerShell, run:

```powershell
cargo build --release
```

The executable is created at `target\release\nigtube.exe`.

Run local tests with:

```powershell
cargo test
```

Some account and download flows need network access and a signed-in account; local tests do not verify those live services.

## Connect your accounts

### Google OAuth

NIGTUBE reads `oauth-client.json` from the repository root when compiling. Create this local file from your Google Cloud OAuth client configuration. It is ignored by Git; never commit it or attach it to an issue.

Desktop apps cannot keep bundled OAuth client credentials confidential. Treat any client secret in a native app as public. Never place server credentials, privileged API keys, or other private secrets in source code or this file. If a credential is exposed, revoke or rotate it with the provider; deleting it from the latest commit does not erase it from Git history.

Google OAuth tokens are saved in Windows Credential Manager. Review or revoke Google access from [your Google Account connections](https://myaccount.google.com/permissions).

### YouTube Music

For personalized Music Home, choose **Connect Music** from the account menu. NIGTUBE explains how to copy request headers from your own signed-in `music.youtube.com` browse request. Paste them only into the app's masked field.

Those headers are account credentials. Connect only in a build you trust. NIGTUBE validates the session against Music Home, saves it in Windows Credential Manager, and sends session-bearing requests only to `music.youtube.com` with redirects disabled. It does not read your browser's cookie database. Disconnect in the app to remove the saved session.

The Google OAuth connection and YouTube Music browser session are separate. OAuth alone does not currently provide personalized Music Home.

## Privacy & security

NIGTUBE has no account of its own. The repository documents no telemetry service. Features that use the network contact the services needed for that feature, including YouTube and Google.

| Data | Where it is stored |
| --- | --- |
| App settings, playback history, download history, and staging files | `%LOCALAPPDATA%\NIGTUBE-Rust` |
| Google OAuth tokens and YouTube Music session credentials | Windows Credential Manager |
| Downloaded music | Your Windows Downloads folder |

Never post OAuth tokens, cookies, authorization headers, or private account data in an issue or chat. To report a vulnerability, follow [SECURITY.md](SECURITY.md).

## Known limitations

- The embedded YouTube player requires WebView2 Runtime.
- Some videos block embedding; autoplay may need a click inside the player.
- Network and upstream service behavior affect online playback and Music Home.
- The YouTube Music protocol is unofficial and can change without notice.
- This project has no signed public release yet.

## Project layout

| Path | Purpose |
| --- | --- |
| `src/` | Rust desktop app, playback, account connections, and UI |
| `browser-bridge/` | Optional browser-session helper |
| `assets/` | NIGTUBE logo and app icon |
| `tests/` | Local test fixtures and browser-bridge tests |

The banner above is an illustration of the app's design direction, not a screenshot. The editable logo is [assets/nigtube-logo.svg](assets/nigtube-logo.svg).

## License

No license file is currently included. Until the project adds one, all rights are reserved; this README does not grant permission to reuse or redistribute the code.
