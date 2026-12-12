# NIGTUBE visual refinement

## References reviewed

- Griffin Wooldridge's first-hand Fable 5.2 UI examples: https://griffinwooldridge.com/blog/claude-fable-5-2-ui-design
  Studied the dashboard image and its hierarchy, restrained accent, light separators and consistent alignment. These are useful principles for a music library with dense metadata.
- Matt Shumer's first-hand review and linked demos: https://somethingbig.ai/fable-5-2-review
  The review also describes the importance of removing unnecessary labels and maintaining a clear visual direction.
- Public creator-attributed work catalogue: https://github.com/liang8989/awesome-fable5-2-videos

## Direction

A quiet charcoal canvas lets album artwork carry the colour. Glass, blur and refraction were removed: every surface is opaque, panels are separated by a lighter fill and a 1px border, and navigation and the player share one dock at the bottom. The dock and the right rail float as rounded panels inset from the window edge; corner radii run 8, 10, 14, 20 and 28px from small controls to panels, and every transition, from hover and press to the sung lyric line and scroll-into-view, runs on one 80 ms motion token (instant when Animations is off). The artwork palette now sets only the accent and the full-screen backdrop, which is mixed into a dark solid so text contrast holds for any cover.

Accessibility targets: WCAG 2.1 AA contrast for text (4.5:1) and control outlines (3:1) on every surface and state fill, checked by unit tests in theme.rs; a 2px focus ring with a 2px gap on all controls; hit targets of at least 36px; no uppercase letter-spaced labels.

Home preserves the account's shelf and song ordering. Each shelf has a responsive row of covers and a View all action for the complete list. The featured album is shown as an uncropped square. The right rail prioritizes the current/next song, with local listening history beneath it.

Search is in the global toolbar, with Ctrl+K focus. Navigation and the player share one dock along the bottom of the window, in place of a side menu: destinations on the left, then a divider, the current song, the centred transport and seek bar, and the player actions. The content column gets the full width. Destinations drop their labels below 1360px; in the narrowest windows the volume slider gives way to the percentage readout, and the song column takes the room the transport does not need, so the title stays legible. Dock controls use a consistent native vector icon set. The transport and seek bar share one centred column; current-track information and secondary controls occupy fixed side columns.

Artist names and durations are parsed for presentation, leaving the service records and lyric matching input intact. View counts and release labels no longer compete with artist credits. Unknown durations remain unknown.

## Verification

The app can export its own OpenGL-rendered frame using `--render-preview <absolute-png-path> --preview-size 1460x960`. `--preview-full` renders the immersive layout. This reads the app's own framebuffer, does not use Windows screen capture, and does not access other windows. Preview mode suppresses song preloading and autoplay. The native window stays hidden.

Reviewed Home at desktop and compact widths, plus the immersive player. Unit checks cover metadata separation, shelf ordering, palette extraction and the existing audio/lyrics routines. The wasm build is also checked. These render checks are visual/layout checks, not a new live playback benchmark.
