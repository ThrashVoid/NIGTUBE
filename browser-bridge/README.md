# SkewPlay Music Bridge

This preview connects SkewPlay's Rust interface to an actual signed-in YouTube Music tab. Google login and cookies stay in the browser. No copied headers or audio URL extraction are used by connected playback.

## One-time setup

1. Start SkewPlay. The installer registers its native bridge for the current Windows user.
2. Open `brave://extensions`, `chrome://extensions` or `edge://extensions` in your browser.
3. Enable Developer mode, choose **Load unpacked**, and select this `browser-bridge` folder.
4. Open YouTube Music and sign in normally. Open the SkewPlay Music Bridge extension and select **Connect Music tab**.
5. In SkewPlay choose **Connect your library** to check status or refresh Home. It will also detect the connection automatically.

Keep the Music tab and browser running. To change accounts, use the account switcher in that Music tab; SkewPlay refreshes its recommendations after detecting the new profile. If you use multiple Music tabs, connect from the tab you want to use.

Playback controls, progress and volume are forwarded to the browser player. Local files still play through the native engine. Browser streaming uses the browser's Windows audio output; the native equalizer does not modify it. Downloads remain a separate feature and do not use this bridge.

This is an unofficial website integration: changes to the Music website may require an extension update. It does not remove ads, unlock Premium, bypass DRM, or guarantee zero network buffering.

The extension can access only music.youtube.com. Its native connection is restricted to the extension ID in the bundled manifest. A private, per-launch local token authenticates the native host to SkewPlay; it never receives Google cookies or passwords.

To repair registration after moving the app, run Register-Bridge.ps1 with -AppPath pointing to SkewPlay.exe. Remove the extension to disable the connection.
