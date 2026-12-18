# NIGTUBE visual refinement

## References reviewed

- Griffin Wooldridge's first-hand Fable 5.2 UI examples: https://griffinwooldridge.com/blog/claude-fable-5-2-ui-design
  Studied the dashboard image and its hierarchy, restrained accent, light separators and consistent alignment. These are useful principles for a music library with dense metadata.
- Matt Shumer's first-hand review and linked demos: https://somethingbig.ai/fable-5-2-review
  The review also describes the importance of removing unnecessary labels and maintaining a clear visual direction.
- Public creator-attributed work catalogue: https://github.com/liang8989/awesome-fable5-2-videos

## Direction

A quiet charcoal canvas lets album artwork carry the colour. The whole window is frosted glass over a soft glow taken from the artwork: sidebar, toolbar, content and rail in the library, and sidebar, top bar and Up next card in full screen. A shader blurs the backdrop under each panel, lifts it slightly, and caps its brightness so secondary text never drops below 4.5:1; cards inside are smoked glass, and menus and dialogs stay opaque with the glass rim so no words show through them. There is no solid setting; solid panels appear only as the fallback on a GPU that can't run the shader. The panels float inset from the window edge; corner radii run 8, 10, 14, 20 and 28px from small controls to panels, and every transition, from hover and press to the sung lyric line and scroll-into-view, runs on one 80 ms motion token (instant when Animations is off). The artwork palette now sets only the accent and the full-screen backdrop, which is mixed into a dark solid so text contrast holds for any cover.

Accessibility targets: WCAG 2.1 AA contrast for text (4.5:1) and control outlines (3:1) on every surface and state fill, checked by unit tests in theme.rs; a 2px focus ring with a 2px gap on all controls; hit targets of at least 36px; no uppercase letter-spaced labels.

Home preserves the account's shelf and song ordering. Each shelf has a responsive row of covers and a View all action for the complete list. The featured album is shown as an uncropped square. The right rail prioritizes the current/next song, with local listening history beneath it.

Search is in the global toolbar, with Ctrl+K focus. Navigation and the player share one folding sidebar, in the library and in full screen alike, so there is no bottom bar anywhere: the brand row (logo and fold button), the destinations, then the current song, seek bar, transport and volume at its foot. The player's controls sit on five equal columns: the transport mirrors around play, and lyrics and queue line up under shuffle and repeat with the volume centred between them. The fold button in the brand row, or Ctrl+B, folds it to an icon strip with tooltips, a cover that opens the full-screen player and a play/pause button, and the logo turns into the unfold button on hover; the fold animates on the motion token and is remembered. The sidebar comes first in Tab order. Its controls use the same native vector icon set as the rest of the app.

Artist names and durations are parsed for presentation, leaving the service records and lyric matching input intact. View counts and release labels no longer compete with artist credits. Unknown durations remain unknown.

## Verification

The app can export its own OpenGL-rendered frame using `--render-preview <absolute-png-path> --preview-size 1460x960`. `--preview-full` renders the immersive layout. This reads the app's own framebuffer, does not use Windows screen capture, and does not access other windows. Preview mode suppresses song preloading and autoplay. The native window stays hidden.

Reviewed Home at desktop and compact widths, plus the immersive player. Unit checks cover metadata separation, shelf ordering, palette extraction and the existing audio/lyrics routines. The wasm build is also checked. These render checks are visual/layout checks, not a new live playback benchmark.

## See-through window

The window is created transparent and the glass pass writes premultiplied alpha, so the desktop composites through it. Nothing is blurred: the app can't read the desktop's pixels, and the brief was translucency, not frosted glass. The field between panes keeps 1 - 0.88c of its opacity and each pane keeps 1 - 0.25c^1.6, where c runs from 0.25 to 1 with the Clearness slider (0.625 at the default 50%). While see-through is on, panes are darkened to 44% of their glass colour so whatever shows through can't wash out their text: at the default, composited over pure white, the brightest empty pane area measures L 0.033, which keeps TEXT_3 at 4.9:1. Full screen holds the field at pane opacity and darkens it, because the lyrics and title sit on it (5.2:1 over white). Menus and dialogs stay opaque. There is no switch to turn see-through off; Appearance keeps only the Clearness slider. Previews composite the captured RGBA frame over a sample wallpaper and over white to check this.

## Liquid glass buttons

Buttons are drawn as liquid glass rather than glassmorphism: there is no backdrop blur and no frosted fill. Each button is a lens painted in rings from the rim inward, so its centre stays nearly clear while the rim thickens and brightens where it faces the light (upper left), a faint back-light runs along the opposite edge, a sheen fades across the upper half and a caustic gathers inside the lower edge. A second inner edge on the lit side gives the glass thickness, and a soft contact shadow lifts it off the panel. Main actions (play, primary pills, selected chips and the switch thumb) use milky glass whose darkest shade still gives the dark label 7:1 or better; secondary pills are clear glass; icon buttons, the account button and sidebar destinations show the lens on hover and keep it while selected. While the pointer is over a button the light swings toward it, pressing squashes the lens wider and shorter around its centre, and the switch knob turns to a clear glass bead while it travels. Hit areas never move.

## Text-thread lyrics

The default lyric view reads like a message thread. A centred header carries the 44 px round cover, artist and title over a soft accent glow. Lines pair up on the right, then the left, with bracketed ad-libs replying from the opposite side. The sung line is a 26 px bold bubble (22 px in narrow windows) with a brighter rim and glow; its fill sweeps white across the words, and the words still to come sit in a cool blue-grey. When the next line starts, the old bubble springs down to 14 px history and everything above slides up and fades under the header. Instrumental breaks show a typing bubble on the side of the next line. Bubbles are buttons that seek, wheel scrolling pauses follow for eight seconds, and with Animations off nothing moves. The lyrics ⋯ menu's Show as a text thread switch brings back the floating style.

## Floating lyrics

Full-screen lyrics follow Apple Music's pattern: large bold lines, the sung line bright and sharp with a sweep that fills it as it is sung, resting lines in the tertiary grey (4.9:1 or better on the capped backdrop), and lines two or more away from the sung one softly blurred. Each line rides its own spring, slightly softer the further below the sung line it sits, so a line change ripples down the column. Lines fade at the column's top and bottom. Hover, keyboard focus and manual scrolling sharpen the text; clicking a line seeks to it, and each line is announced as a button. With Animations off there is no motion, blur or sweep.


## Polish pass

A close review of every screen led to these refinements:

- **Colour:** the warm-tinted greys became a neutral ramp, so the artwork glow is the only warmth on screen. Secondary text is a little brighter and still measures 4.7:1 or more on the glass.
- **Icons:** one stroke weight (1.5 px, 1.75 px at 22 px and up) with round ends, a redrawn queue and lyrics glyph, and a new sidebar icon for the fold button. Icon buttons have round hover washes and no press shrink.
- **Sidebar:** the brand row holds the fold button, which replaced the edge handle. With nothing playing, the player shrinks to a one-line note. Selected items are a soft pill without the edge bar.
- **Sliders and switches:** a 36 px grab area, a brighter track, a fill that warms toward the accent, and an origin tick for settings that go both ways (Preamp fills from 0 dB). Switch knobs keep their size and pick a dark or light knob from the accent.
- **Full screen:** the Artwork / Lyrics switch sits on the centre of the top bar. The Up next card shows up to six songs and its foot lines up with the artwork; "See all" opens the queue. The duplicate Queue button is gone, since the sidebar player has one.
- **Lyrics:** the words start below the top bar and fade in and out on eased bands (longer at the foot), the sung line sits a little lower, and the artwork block is centred beside them with the LRCLIB note at the column's foot.
- **Rail:** one heading style, and only the download button in its header, since the sidebar player already opens full screen, lyrics and the queue.
- **Queue:** it opens beside the sidebar, its foot level with the queue button that opened it. Played songs step down one text level instead of fading below contrast, and the reorder grip stays visible at rest.
- **Small things:** a capsule search field, 36 px shelf arrows and card menu buttons, menu rows with more room around their icons and full-width separators, and a primary button with a visible hover.

## Cover backdrop

While a song is loaded, the glass pass draws its cover instead of the desktop. The app fetches the cover once per track, crops the centre square (removing the 4:3 letterbox of hqdefault thumbnails), shrinks it to 64x64 and blurs it (sigma 3.2) on a background thread, then uploads it as a linear-filtered texture; only the two covers in use stay on the GPU. The shader scales it to cover the window, zooms 1.3x so its edges never show, drifts it slowly when animations are on, raises saturation by 35%, multiplies it by 0.26, and then applies the same FIELD_CAP and PANE_CAP as before, so measured empty areas stay at or under L 0.033 (TEXT_3 at 4.9:1 or better) on a bright, saturated test cover. With the cover showing, every layer is opaque, the see-through darkening is switched off, and the pane frost is thinned so the cover's colour carries through. Covers crossfade in 0.35 s between songs, and the backdrop fades out in 0.3 s on stop. The thread lyrics' accent lamp fades out while a cover shows, because the cover already lights the view. The home-clear preview now uses the idle fixture, since a playing fixture is opaque.
