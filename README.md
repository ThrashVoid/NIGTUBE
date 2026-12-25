# NIGTUBE

A native Windows music player built with Rust. NIGTUBE brings YouTube Music discovery, a local music library, downloads, lyrics, a playback queue, and audio effects into one desktop app.

![NIGTUBE logo](assets/nigtube-logo.png)

> **Project status:** Active development. Builds and service integrations can change as YouTube and YouTube Music change. There is no signed public release yet; build from source and review the code before connecting an account.

## Features

- Browse personalized YouTube Music Home shelves and search your library.
- Play online selections with the official embedded YouTube player; use native streaming when embedding is unavailable.
- Play local audio and manage a queue, playback history, lyrics, and downloads.
- Apply an equalizer and audio effects to native playback.
- Connect a YouTube Music browser session for personalized Music Home, recommendations, search, and playlists.
- Connect Google OAuth for YouTube Data API features.
- Use Windows media keys and taskbar playback controls.

Some YouTube recordings disallow embedding, autoplay may require a click, and service behavior depends on your account, region, network, and upstream changes. The YouTube Music integration uses an unofficial protocol and may stop working without notice.

## Requirements

- Windows 10 or 11, 64-bit.
- Microsoft Edge WebView2 Runtime for embedded playback.
- A Rust toolchain and Microsoft C++ Build Tools to build from source.
- A local Google OAuth client configuration to compile Google OAuth support. See [Google OAuth setup](#google-oauth-setup).

FFmpeg and Node.js are used by the existing local download workflow where available. They are not needed for ordinary playback.

## Build from source

1. Install [Rust](https://www.rust-lang.org/tools/install) and Microsoft C++ Build Tools.
2. Create the local OAuth configuration described below if you need Google OAuth support.
3. From Developer PowerShell, run:

```powershell
cargo build --release
```

The executable is written to `target\release\nigtube.exe`.

To run the test suite:

```powershell
cargo test
```

Some account and download flows require an authenticated account and network access; ordinary local tests do not represent those live service checks.

## Google OAuth setup

NIGTUBE expects a local `oauth-client.json` at the repository root when compiling. Create it from your own Google Cloud OAuth client configuration. Keep it out of commits and issue attachments; the repository ignores this path.

A desktop app is distributed to users and cannot keep a bundled OAuth client secret confidential. Treat any client secret in a native app configuration as public. Do not put server credentials, private API keys, or other privileged secrets in this file or in source code. If a credential was exposed, revoke or rotate it in the provider console; removing it from the latest commit does not remove it from Git history.

Google OAuth tokens are stored in Windows Credential Manager. You can review and revoke Google account access at [Google Account connections](https://myaccount.google.com/permissions).

## YouTube Music session

To load personalized Music Home, connect a browser session from the account menu. NIGTUBE describes how to copy request headers from a signed-in `music.youtube.com` browse request. Paste them only into NIGTUBE's masked field.

These headers are account credentials. Only connect accounts in a build you trust. NIGTUBE validates the session against Music Home, stores it in Windows Credential Manager, and sends session-bearing requests only to `music.youtube.com` with redirects disabled. It does not read your browser cookie database. Disconnect the account in the app to remove the saved session.

The Google OAuth connection and the YouTube Music browser session are separate. OAuth alone does not currently provide personalized Music Home.

## Data and privacy

- App settings, download history, staging files, and playback history live under `%LOCALAPPDATA%\NIGTUBE-Rust`.
- OAuth tokens and YouTube Music session credentials are stored in Windows Credential Manager.
- NIGTUBE has no account of its own. This repository documents no telemetry service.
- Online playback and account features contact YouTube, Google, and other services required by the feature you use. Your use of those services remains subject to their terms and privacy policies.
- Downloaded music is saved to your Windows Downloads folder.

## Security

Please report suspected vulnerabilities privately. Read [SECURITY.md](SECURITY.md) for the supported reporting path and credential handling guidance.

Never commit OAuth configuration, tokens, browser cookies, or private credentials. If a credential enters Git history, revoke it immediately and follow the provider's rotation process; deleting the current file is not enough.

## Development

The application is primarily Rust, with a small browser extension under `browser-bridge/` for the optional browser-session connection. Source lives in `src/`; the editable logo is `assets/nigtube-logo.svg`.

Bug reports should include the app version or commit, Windows version, reproduction steps, and relevant redacted logs. Do not attach cookies, OAuth tokens, authorization headers, or private account data.

## License

No license file is currently included. Until the project adds one, all rights are reserved and reuse or redistribution is not granted by this README.
