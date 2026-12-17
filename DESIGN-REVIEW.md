# NIGTUBE visual refinement

## References reviewed

- Griffin Wooldridge's first-hand Fable 5.2 UI examples: https://griffinwooldridge.com/blog/claude-fable-5-2-ui-design
  Studied the dashboard image and its hierarchy, restrained accent, light separators and consistent alignment. These are useful principles for a music library with dense metadata.
- Matt Shumer's first-hand review and linked demos: https://somethingbig.ai/fable-5-2-review
  The review also describes the importance of removing unnecessary labels and maintaining a clear visual direction.
- Public creator-attributed work catalogue: https://github.com/liang8989/awesome-fable5-2-videos

## Direction

A quiet charcoal canvas lets album artwork carry the colour. The whole window is frosted glass over a soft glow taken from the artwork: sidebar, toolbar, content and rail in the library, and sidebar, top bar and Up next card in full screen. A shader blurs the backdrop under each panel, lifts it slightly, and caps its brightness so secondary text never drops below 4.5:1; cards inside are smoked glass, and menus and dialogs stay opaque with the glass rim so no words show through them. A Glass switch (sidebar and Appearance) turns every panel solid. The panels float inset from the window edge; corner radii run 8, 10, 14, 20 and 28px from small controls to panels, and every transition, from hover and press to the sung lyric line and scroll-into-view, runs on one 80 ms motion token (instant when Animations is off). The artwork palette now sets only the accent and the full-screen backdrop, which is mixed into a dark solid so text contrast holds for any cover.

Accessibility targets: WCAG 2.1 AA contrast for text (4.5:1) and control outlines (3:1) on every surface and state fill, checked by unit tests in theme.rs; a 2px focus ring with a 2px gap on all controls; hit targets of at least 36px; no uppercase letter-spaced labels.

Home preserves the account's shelf and song ordering. Each shelf has a responsive row of covers and a View all action for the complete list. The featured album is shown as an uncropped square. The right rail prioritizes the current/next song, with local listening history beneath it.

Search is in the global toolbar, with Ctrl+K focus. Navigation and the player share one folding sidebar, in the library and in full screen alike, so there is no bottom bar anywhere: the brand, the destinations, the Glass switch, then the current song, seek bar, transport and volume at its foot. The player's controls sit on five equal columns: the transport mirrors around play, and lyrics and queue line up under shuffle and repeat with the volume centred between them. A round handle on its edge, or Ctrl+B, folds it to an icon strip with tooltips, a cover that opens the full-screen player and a play/pause button; the fold animates on the motion token and is remembered. The sidebar comes first in Tab order. Its controls use the same native vector icon set as the rest of the app.

Artist names and durations are parsed for presentation, leaving the service records and lyric matching input intact. View counts and release labels no longer compete with artist credits. Unknown durations remain unknown.

## Verification

The app can export its own OpenGL-rendered frame using `--render-preview <absolute-png-path> --preview-size 1460x960`. `--preview-full` renders the immersive layout. This reads the app's own framebuffer, does not use Windows screen capture, and does not access other windows. Preview mode suppresses song preloading and autoplay. The native window stays hidden.

Reviewed Home at desktop and compact widths, plus the immersive player. Unit checks cover metadata separation, shelf ordering, palette extraction and the existing audio/lyrics routines. The wasm build is also checked. These render checks are visual/layout checks, not a new live playback benchmark.

## Floating lyrics

Full-screen lyrics follow Apple Music's pattern: large bold lines, the sung line bright and sharp with a sweep that fills it as it is sung, resting lines in the tertiary grey (4.9:1 or better on the capped backdrop), and lines two or more away from the sung one softly blurred. Each line rides its own spring, slightly softer the further below the sung line it sits, so a line change ripples down the column. Lines fade at the column's top and bottom. Hover, keyboard focus and manual scrolling sharpen the text; clicking a line seeks to it, and each line is announced as a button. With Animations off there is no motion, blur or sweep.

