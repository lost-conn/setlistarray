# Working in this repository

## Never open a window on the developer's display

This is a GUI app and verifying it means running it. **Run it through
`scripts/with-display.sh`, which puts it on a private, invisible Xvfb at `:99`,
never on `:0`.**

```bash
scripts/with-display.sh cargo run --release          # the app, invisibly
scripts/with-display.sh cargo run --release --seed   # ...with demo content
eval "$(scripts/with-display.sh --export)"           # point this shell at :99
scripts/with-display.sh --stop                       # tear the display down
```

`scripts/screenshot.sh` re-enters that wrapper itself, so the visual net is
already safe to run as-is.

**The wrapper is necessary and not sufficient.** It moves the app; it cannot
move a dialog the app does not draw. (It only moves the app because it launches
with `env -u WAYLAND_DISPLAY` — this is a Wayland session, and winit ignores
`DISPLAY` entirely when `WAYLAND_DISPLAY` is set. Card E3 found that hole the
hard way; if you ever start the app without the wrapper, unset it yourself.)

`rfd` here is built on `xdg-portal`
(`Cargo.lock` has `ashpd` and no `gtk3`), so `pick_file` opens nothing itself —
it asks `org.freedesktop.portal.Desktop`, and the chooser is drawn by
`xdg-desktop-portal-gtk`, a process this app did not start and whose
environment says `DISPLAY=:0`. **So never trigger a real file dialog.** Set
`SLA_PICK_FILE` to the path the dialog would have returned (empty means
"cancelled") — see `PICK_OVERRIDE` in `src/picker.rs`. The same caution applies
to anything else that hands work to a session service rather than drawing it:
portals, notifications, `xdg-open`.

Why the rule exists: on 2026-08-28 an agent verifying the file picker (card D3)
launched the app on the real desktop and opened native file dialogs on it,
repeatedly, while the machine's owner was working. Focus theft is not a neutral
side effect of a test. This applies to anything that maps a window —
`cargo run`, `rfd` dialogs, `xdg-open`, a probe binary.

The display is deliberately configured at a **1.25x scale factor**
(`WINIT_X11_SCALE_FACTOR`), because that is what
`scripts/screenshot-baseline.json` was measured at and several of its checks
count absolute pixels. Do not "fix" a red net by re-baselining at 1x.

## Do not run `cargo fmt`

103 pre-existing diffs are the baseline, and `cargo fmt -- <file>` rewrites the
whole crate rather than the file named. Match the surrounding style by hand.

## Rinch is a pinned revision; rhypedb is still a path

`Cargo.toml` pins `rinch`, `rinch-android`, `rinch-http` and
`rinch-tabler-icons` to a **git revision** of github.com/lost-conn/rinch, our
fork, all six entries on the same rev on purpose — mixed revisions compile two copies of
`rinch-core` and hand the two shells different `DomDocument` traits.
`../rhypedb-main` is still a path dependency.

The fork, since 2026-12-31 (card P1), because the iPhone and Mac work is newer
than anything upstream has merged. Its `apple` branch is upstream's `develop`
plus the commits offered there as PRs, and nothing else; when those have landed
the pin goes back to joeleaver/rinch. Bump `RINCH_REV` in
`.github/siblings.env` with it: the Play build takes rinch's Java from there.

This was a path until 2026-09-21 (card A1). It used to point at `../rinch-fixes`, an
integration branch carrying fixes not yet upstream; every one of those has since
landed, so the working tree is no longer load-bearing. **The checkout is still
there and is still where framework work happens** — fix a rinch bug there, PR it
upstream (`docs/RINCH.md` has the list and the shape), then bump the rev here.

To build this app against a local rinch, add a `[patch]` rather than editing
those lines back to paths:

```toml
[patch."https://github.com/lost-conn/rinch.git"]
rinch = { path = "../rinch/crates/rinch" }
# ...and rinch-android, rinch-http and rinch-tabler-icons, the same way.
```

Why that matters: under the old path deps, which branch happened to be checked
out in a sibling directory silently decided what this app was built from. A
`git checkout` next door changed the app without changing a line here.

## The house style

Comments and commit messages here are long-form narrative prose that explain
*why*, including the failure that motivated the code. A new comment should read
like the ones around it. `scripts/screenshot.sh` and the `note` fields in
`scripts/screenshot-baseline.json` are the clearest examples.

## Android

A device is usually attached: `~/Android/Sdk/platform-tools/adb` (not on PATH),
serial `ZY22FD66GZ`, a moto g stylus 5G. `./build-apk.sh` builds the APK — with
rinch's GPU shell, since card K41; `--software` builds the tiny-skia one.
Anything found on hardware is worth turning into a `cargo test` that fails on a
laptop — see cards K15 and K20 for that pattern.

**Never measure frame rate from inside the app.** Card K39 timed frames
in-process, reported 8.33ms p50 on a screen the owner could see was not smooth,
and three cards were written on top of that number before K40 caught it. An
in-process timer measures how long the app took to hand a frame over; it says
nothing about whether the compositor ever showed it. Use
`scripts/frame-probe.sh`, which reads `dumpsys SurfaceFlinger --latency` and
insists on a stock-app control (`--control`) on the same panel in the same
minute. Report p50, p95, p99 and missed refreshes — never a median alone, which
was identical for the two painters that differ by 15fps.
