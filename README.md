# NIGTUBE Rust

Install with NIGTUBE-Setup.exe: it installs for your Windows account only (no administrator prompt), adds Start menu and desktop shortcuts, installs the Microsoft Edge WebView2 Runtime if the PC lacks it, and opens NIGTUBE. Then choose Sign in with Google: Google's own sign-in page opens inside NIGTUBE, and once you are signed in, Home, search and playlists load. Uninstall from Settings > Apps. Build the installer with scripts/build-installer.sh after a Windows release build. The desktop UI and backend are Rust. Online playback uses the visible official YouTube player through Windows WebView2; local MP3 playback uses rodio. No Electron runtime is included. yt-dlp is an external download helper; this PC's existing FFmpeg and Node installations are used when preparing audio.

The header has a library-aligned brand, Home control, search field, and account/settings controls at the right edge. Home no longer uses the four demo tracks. It displays shelves returned by the connected YouTube Music account, retaining the response order. Music may vary its recommendations by session, region, and channel profile.

## Connect Music Home

The live service rejected read-only OAuth with HTTP 403 and rejected a broader OAuth token with HTTP 400. This reproduces the upstream OAuth issue at https://github.com/sigma67/ytmusicapi/issues/813. Repeating OAuth sign-in does not fix that service failure.

Use Connect Music browser session in the account menu or on Home. The dialog explains how to copy request headers from your own signed-in music.youtube.com browse request using browser developer tools. Paste only into the masked field in NIGTUBE, never into a chat or public issue. The app validates the session against Music Home before storing it. Browser session credentials grant account access; only use a build you trust.

Session data is stored in Windows Credential Manager, split into credential entries to accommodate its per-entry size limit. Requests containing the session are confined to music.youtube.com with redirects disabled. NIGTUBE does not import the browser's cookie database. Recommendations, search, and playlists use the Music session together, avoiding an OAuth account/browser account mix. A successful Google account switch clears the previous Music browser session; Disconnect clears both connections.

Google OAuth remains available for YouTube Data API search and playlists. Previously approved Google permissions can be reviewed at https://myaccount.google.com/permissions. NIGTUBE does not request broader permission automatically.

## Storage and playback

Completed MP3s are saved to the Windows Downloads folder. App preferences, download history, staging files, and legacy playback cache are under LocalAppData/NIGTUBE-Rust. Online selections first use the official embedded player. If the player rejects embedding or cannot start, NIGTUBE switches the selected track to native streaming. That fallback can require stream URL resolution. Rejected tracks are remembered for the current app session. Local downloads open directly in the native player. MP3 export is a separate download action.

The embedded player stays visible in Now Playing and full-screen views. Transport controls, seek, volume, media keys, queue advancement and lyrics timing use its playback state. Recordings that disable embedding use native streaming automatically when the normal stream is available. Deleted or otherwise unavailable recordings still show an error. Autoplay can require clicking Play inside the video. Normal buffering still depends on the network and service. Microsoft Edge WebView2 Runtime is required.

Embedded audio uses the browser and Windows output route. NIGTUBE's native equalizer and device selector apply to local MP3s and native streaming fallback. The library account connection and the embedded browser's login are separate.

Use Expand in the player, click the current song's small cover, or press F11 for the full-screen Now Playing view. It shows large artwork, title/artist, the floating transport, volume/output controls and MP3 download. Esc, Exit full screen or Back to library returns to the library. Lyrics timing is unchanged and remains a separate follow-up.

The public website backend is not deployed. Google public availability remains subject to the project's publishing and verification status.

## Build

Install Rust and Microsoft C++ Build Tools, open Developer PowerShell, then run cargo build --release. The desktop OAuth client configuration must exist at oauth-client.json for compilation. User tokens must never be placed in the source tree. cargo test runs the local tests; authenticated Music Home and real download tests are opt-in integration tests.

Read-only Music protocol references: https://github.com/sigma67/ytmusicapi (browsing, context, browser authorization). NIGTUBE implements this in Rust and does not run Python or ytmusicapi. The Music endpoint is unofficial and may change.

Current Chromium connection shortcut: in Developer Tools / Network, filter for next, reload Music Home, right-click a successful next request, then Copy / Copy as cURL (bash). Paste that text into NIGTUBE's hidden field. NIGTUBE parses this text as data and never executes cURL, a shell, or the copied request body. It accepts session data only for HTTPS music.youtube.com URLs. Plain request headers and ytmusicapi-style header JSON are also accepted.

## Audio output and effects

Use Audio in the header or Output in the player. System default follows the Windows default output, including changes while NIGTUBE is open (checked every second). A fixed device selection is saved across restarts. The engine tries supported formats on the requested endpoint only; it no longer silently switches to laptop speakers if opening another device fails. A disconnected selection pauses routing and reports the problem; it retries when the device returns. Switching outputs preserves the playback position and paused/playing state.

Effects are applied during native playback, including local MP3 playback. Controls include a 10-band equalizer (31 Hz–16 kHz), preamp, bass and treble shelves, a voice presence filter, stereo width, algorithmic reverb, RMS-based volume stabilization, night compression, and a peak limiter. Changes are applied live with filter/gain smoothing. Output, volume and effect settings are stored in LocalAppData/NIGTUBE-Rust/audio.json. Effects start bypassed; choose a preset or enable them.

Presets: Flat, Music, Movie, Gaming, Communication, Smart (adaptive volume stabilization), Bass boost, Vocal, Treble boost, Rock, Pop, Jazz, Classical, Electronic. Manual edits appear as Custom.

These are NIGTUBE's independently implemented Rust effects. They do not embed or control the proprietary Nahimic engine. Stereo width is a stereo effect, not a licensed Nahimic surround/HRTF implementation. Microphone noise suppression and game Sound Tracker are outside this music playback path. Downloaded MP3 files are not rewritten by playback effects.

## Logo and startup

The NIGTUBE identity uses three white rounded sound bars that taper into a play silhouette on a black disc. The same Rust pixel generator supplies the native window icon and the seven-resolution Windows EXE icon resource (16–256 px). The editable vector master is assets/nigtube-logo.svg. The Windows build requires the Windows SDK resource compiler, rc.exe.

A silent 1.8-second native intro resolves the three bars with a short stagger, fades in a spaced wordmark, and fades into the loaded UI. Home/account work continues behind it. Click or press a key to skip. Disabling background animation in Appearance reduces the intro to a brief static mark; Replay logo intro replays it. No external video or browser runtime is used.

## Artwork layout

The refined interface uses a charcoal canvas with restrained artwork lighting, cover-led Home shelves and a global search field (Ctrl+K). View all opens every song in the original shelf order. The right rail places current artwork before listening history. Vector icons and a centred transport/seek column provide consistent controls. Service metadata remains intact; artist and duration display are separated by the presentation module. DESIGN-REVIEW.md records the reference study and verification approach.

Buttons use consistent rounded shapes, neutral secondary surfaces, and a pink primary action. Hover fades in over 80 ms, pressing gives a small inset, and keyboard focus has a visible 2px ring. Hit areas remain fixed during animation. Disabled controls do not respond to clicks; transport skip and current-song download controls are disabled when unavailable. Every transition (hover, press, switches, card lift, the sung lyric line, and scrolling a lyric or focused control into view) uses the same 80 ms motion token or a small multiple of it, and turning off Animations in Appearance makes all of them instant.

The sidebar and the right rail float as frosted glass panels (28px corners) inset 12px from the window edge. The glass is drawn by a small GLSL shader (src/glass.rs, src/glass.frag) that blurs a soft, artwork-tinted backdrop under each panel, adds a light rim and a drop shadow, and caps how bright a panel can get, so secondary text keeps at least 4.5:1 contrast on any cover. Appearance and the sidebar both have a Glass switch; with it off, or on a GPU where the shader can't start, the same panels are drawn solid. Body text, secondary text and control outlines are tested to meet WCAG 2.1 AA contrast (theme.rs tests), keyboard focus shows a 2px light-blue ring with a gap on every control, and hit targets are at least 36px.

The desktop layout fills the window and starts maximized, with a top toolbar (logo, back and forward, search, refresh, appearance and account), featured artwork banner, song table, right-hand shortcuts/listening panel, and a folding sidebar on the left that holds navigation (Home, Search, Playlists, Downloads, Lyrics and Audio & effects) with the player at its foot. The round handle on the sidebar's edge, or Ctrl+B, folds it to a 72px strip of icons with their names as tooltips, and the folded player keeps the cover (which opens full screen) and play/pause. The choice is remembered between runs. The player remains visible independently of content scrolling, with current artwork/title and transport controls. Existing Music Home shelves retain their server ordering; remaining shelves are available farther down Home. Audio/effects, account controls, downloads and lyrics remain accessible.

Desktop typography uses the installed Windows Segoe UI regular and Semibold fonts, with larger song labels. Both normal and heading text retain egui's built-in fallbacks plus installed Segoe UI Symbols, Segoe UI Emoji and Nirmala for broader symbol/emoji and Indic-script coverage. Missing system fonts are skipped safely. Emoji outlines are monochrome; the current renderer does not provide colour emoji or full complex-script shaping. Windows fonts are loaded locally, not redistributed in the executable.

The accent colour and the full-screen player's backdrop follow the selected song or album artwork. A Rust palette extractor ignores black letterboxing and neutral highlights and chooses the dominant hue; the backdrop mixes that hue into a dark solid colour so text stays readable over any cover. Monochrome covers use a neutral palette. Appearance's Animations switch stops playing indicators, loading shimmer and transitions. WebP cover art is supported alongside JPEG/PNG.

Recently played entries are local app history, recorded only after playback has loaded successfully and started. They are saved in LocalAppData/NIGTUBE-Rust/recent.json; the app does not write YouTube listening history for this panel. Before any local listening history exists, the right panel shows actual downloaded music instead.

The lyrics action opens an immersive full-screen view with cover artwork, large synchronized words, and broad moving artwork-coloured ambient lighting. Lyrics settings hold follow playback, timing offset, and refresh. Click a timed line to seek; Album artwork switches to the full-screen cover view, and Esc returns to the library. Reduced motion freezes the background. The player uses independently bounded song, centered transport, and action areas so controls keep their alignment across window widths.

## Listening controls

The queue button in the player opens a reorderable list. Drag a row, double-click to play, or use its right-click menu. Song artwork and song rows offer Play next, Add to queue, and Download MP3. Shuffle prepares its actual next choices; repeat cycles through Off, Queue, and Song. At the end of a song the queue advances automatically. Queue ordering is kept for the current app session.

Selecting another song keeps the current sink playing while the replacement decoder prepares. An unsuccessful preparation keeps the existing song available. Local files are reused directly, and completed downloads are preferred over online streams. Cold online selections still depend on service delays and network speed; this change does not promise zero buffering.

Timed lyrics fade between active states without changing their row size. Explicit blank LRC timestamps and the intro before the first timestamp are treated as instrumental sections; timing gaps alone are not guessed as silence. Manual lyric scrolling pauses follow for eight seconds. Resume follow restores it immediately. Reduced motion disables the highlight animation.

The Downloads page uses cover-led rows with distinct queued, downloading, conversion, saved, cancelled, and failed states. Retry reuses the existing job. Show in folder selects a completed MP3 in Explorer.

Windows integration uses System Media Transport Controls for media keys, playback status, title/artist, artwork, and position. Taskbar thumbnail buttons provide Previous, Play/Pause, and Next. Windows controls route through the same player and queue as the in-app controls. References: https://docs.rs/souvlaki/0.8.3/souvlaki/ and https://learn.microsoft.com/en-us/windows/apps/develop/media-playback/integrate-with-systemmediatransportcontrols

Development previews can load a JSON fixture only when --render-preview is present. They render the app's own OpenGL framebuffer; they do not capture the desktop. Preview fixture data never starts audio playback.
Search provides immediate local matches and live account completions after a short typing pause. Use Up/Down to choose, Enter to search, Escape to close, or click a suggestion. Obsolete responses are ignored, requests are bounded, and account changes clear the in-memory suggestion cache and recent searches.

Legacy native streaming implementation (retained in source): playback joins a selected song's in-progress preload rather than opening a second decoder. Selected preloads remain valid when upcoming-track warming changes. A new stream is attempted immediately; only an early transient forbidden response gets one short warm-up retry. Cold resolver and container setup can still take time.

Player volume uses integer 0–100% steps with an editable percentage readout. Drag the percentage, click it to type a value, or use the slider (shown when the window is wide enough). Updates reach the snapshot immediately, and the output worker coalesces old drag messages to the latest gain. The control adjusts NIGTUBE's player gain independently of Windows system volume.

Progressive AAC/M4A playback now discovers only the opening MP4 metadata before decoding, then enables range-backed seeking. This avoids Symphonia's initial whole-file atom scan on network streams. Non-progressive MP4 sources retain the previous fully seekable fallback. Local files keep the existing decoder. The first two Home/search choices receive ready decoders, and up to four additional visible choices receive lightweight URL lookup using two bounded workers.

Measured on this PC: the original decoder took roughly 11–12 seconds after connection to produce samples; the progressive decoder took about 27 ms. With an already resolved URL, connection plus decoder startup measured about 305 ms. A completely cold lookup still measured about 11 seconds including resolver and initial server wait. These are observed runs, not latency guarantees. Tests compare decoded samples and seek output against the existing decoder and check complete-stream length. Decoder behavior reference: https://github.com/pdeljanov/Symphonia/blob/v0.5.5/symphonia-format-isomp4/src/demuxer.rs

Notifications now use a compact toast without a window title, positioned above the player. They dismiss after four seconds, pause dismissal while hovered, and offer a close button plus the relevant action. Stream lookup now first uses the documented visionOS client with unused initial-data extraction omitted, retaining normal format-discovery fallback when necessary. A transient forbidden response follows the reported stream availability time rather than imposing five seconds from resolution. Cold lookup plus first decoded samples measured 4.25 s and 3.69 s for two public songs on this PC; actual timing varies with the service and connection.

Online playback now uses a visible YouTube IFrame player hosted by Windows WebView2 inside the Rust app. Embedded selections avoid URL resolution; rejected embeddings use the native stream resolver as a fallback. Local MP3 playback retains native effects and device selection. Online output uses the browser and Windows route. Queue, seek, volume, lyrics timing and media keys share embedded playback state. Library login remains separate from the browser player session. Some videos do not allow embedding, and autoplay may require a click inside the video. WebView2 Runtime is required.

Home now uses account-specific Music client context, selected account/channel headers, and section-level continuation pages. Shelf and item order come from the service, including artist recommendations. The Home viewport has a bounded scroll area, fixed header/player regions, and preview clipping inherited from its parent. Embedded video bounds use physical display pixels and a fully visible reserved artwork rectangle; no fallback overlay is positioned over Home content.

Personal Home is shown only after the Music account menu confirms an active signed-in profile, with one exception: a cached Home from the same saved session (LocalAppData/NIGTUBE-Rust/home-cache.json; no credentials; profile display name, shelf titles and track metadata; expires after 7 days; deleted on disconnect or account switch) may be shown while it is re-verified, with a refreshing indicator. A saved cookie entry or successful public browse response alone is not treated as proof of authentication. Expired sessions show reconnect guidance and do not populate Home with public recommendations. The verified profile appears under Your account.

## Load and playback latency

Music requests share one keep-alive HTTPS client per host with gzip responses, so Home, search and playlists reuse the connection instead of a new TLS handshake per request. The saved Music session is read from Windows Credential Manager once per run and kept in memory only. The Music page configuration is reused for six hours (a rejected request still refreshes it). Home's account check and first page run concurrently; shelves appear after the first page while later pages continue loading. One Home load uses the session read when it started for every request, and its result is ignored and not cached if a different account was connected meanwhile. If a later page fails, the pages already loaded are kept.

The last verified Home is saved to LocalAppData/NIGTUBE-Rust/home-cache.json and shown immediately at launch while a fresh copy loads. It contains only displayed metadata (profile display name without any email address, shelf titles, track IDs/titles/artists/artwork URLs) and a hash of non-secret session identifiers; no cookies, headers or tokens. It is ignored for a different saved session, expires after seven days, and is deleted when the session is signed out or rejected (account check not confirmed, HTTP 401/403, logged-out response), on Disconnect and on Google account switch. Network trouble, timeouts and server errors keep the cache and the shelves already shown, with a short notice; a small "Refreshing…" indicator shows while cached Home is being refreshed. Only the first few tracks of the first shelf are prepared in advance, once the fresh Home has finished loading.

Native stream lookup first asks the public InnerTube player endpoint directly (no cookies, no account data) and falls back to yt-dlp when that is refused or the audio server rejects the URL; two consecutive failures of the route itself (HTTP errors, bot check, unexpected responses, refused audio URLs) pause the direct route for ten minutes; failures specific to one song (age restriction, sign-in required for that video, unplayable, no AAC format) do not count. Concurrent lookups of the same song, including the re-lookup after a refused URL, share one request. Set NIGTUBE_DIRECT_STREAMS=0 to always use yt-dlp. Resolved URLs are reused until shortly before their own expiry instead of a fixed 15 minutes; a reused URL that is refused is resolved again once.

Set NIGTUBE_TRACE=1 to print phase timings to stderr (release builds have no console, so also set NIGTUBE_TRACE_FILE to a file path, e.g. `$env:NIGTUBE_TRACE=1; $env:NIGTUBE_TRACE_FILE="$PWD\trace.txt"; .\NIGTUBE.exe`). Lines cover Credential Manager reads, each Music request, the configuration page, Home cache hit/miss, first shelves, continuation pages, stream lookup (direct or yt-dlp), stream open/decoder start, and click-to-audible time per song with the winning route. Trace output never includes cookies, headers, tokens or stream URLs.
