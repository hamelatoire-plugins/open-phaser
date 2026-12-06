# Open Phaser

A stereo phaser in VST3 and CLAP formats (plus Audio Unit on macOS), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui: a chain of all-pass stages swept
by an LFO, locked to your song's tempo if you like, blended with the dry sound to cut moving
notches through the spectrum.

<img src="docs/screenshots/plugin.png" alt="Open Phaser's simple view on the Eighth Pulse preset, six stages and 50% feedback: the response curve of each channel with three deep notches, the trail of the notches sweeping back and forth below it, the LFO's triangle with a dot for each channel, input and output meters with a dry/wet bar, the rate, depth, stages, feedback, mix and output knobs, and an orange note that the shape and center are also set in the advanced view" width="760">

- **2 to 12 all-pass stages**, in pairs: every two stages make one notch, so 12 stages give six.
  Changing the count crossfades instead of clicking.
- **Rate** from 0.02 to 10 Hz, or **synced** to the host's tempo from 8 bars to 1/32
  (straight, dotted or triplet). Synced, the LFO follows the song position, so it sweeps the
  same way on every playback. A **sine** or **triangle** LFO.
- **Depth**: how far the notches sweep, up to three octaves either side of the **Center**
  (50 Hz to 5 kHz).
- **Feedback** from -90% to +90%: sharper notches with resonant peaks between them. The level is
  compensated, so turning it up changes the colour more than the loudness.
- **Stereo**: how far ahead the right channel's LFO runs of the left's, up to 180°, where the
  channels sweep in opposite directions.
- **Ten factory presets** in the header's Preset menu, free-running and synced: Gentle Sweep,
  Vintage Swirl, Jet Sweep, Funky Keys, Eighth Pulse, Two-Bar Drift, Wide Pad, Hollow Tube,
  Bass Phase and Underwater Vibrato. A preset sets every knob except Output, goes through the
  host so it can be undone, and the menu reads "Custom" once a knob moves
  ([ADR 0011](docs/adr/0011-factory-presets.md)).
- **Simple and advanced views**, picked at the top of the window. The simple view (the default)
  shows Rate with its Hz/Sync switch, Depth, Stages, Feedback, Mix and Output; the advanced view
  adds the LFO's Shape, the Center and the Stereo offset. Hidden controls keep working as set, and
  the simple view names any that are away from their defaults ("Also set in Advanced: …"; click it
  to open the advanced view). The view is saved with the session
  ([ADR 0013](docs/adr/0013-simple-and-advanced-views.md)).

  <img src="docs/screenshots/plugin-advanced.png" alt="The advanced view on the same preset, adding the Stereo knob, the Sine and Tri shape switch and the Center knob" width="760">
- **User presets** in the same Preset menu: **Save** the current settings under a name, load them
  later, and **Delete** them. Each is a JSON file in `Documents\Hamelatoire\Open Phaser\Presets`
  on Windows, `~/Documents/Hamelatoire/Open Phaser/Presets` on Linux, or
  `~/Library/Audio/Presets/Hamelatoire/Open Phaser/Presets` on macOS; the **Folder** button opens
  it, and copying a file there shares the preset ([ADR 0014](docs/adr/0014-user-presets.md)).
- **Mix** with the dry sound (50% makes the deepest notches, and at 0% the dry signal comes
  through bit for bit) and **Output** gain.
- The **response of each channel** as it is right now, with the **notches' trail** over the
  last few seconds below it, the **LFO's shape** with where each channel is in it, the mix, and
  **input and output meters**.
- Mono or stereo, with no latency. Drag the corner to resize the window. Drag a knob up or down
  to turn it, hold Shift for fine steps, and double-click to reset it.

## How it works

Each channel runs its input through a chain of first-order all-pass filters, all at the corner
frequency the LFO sets for that sample. An all-pass leaves every frequency's level alone and
only turns its phase, more and more towards the top; mixed with the dry signal, the
frequencies the chain turns by an odd multiple of 180° cancel out, which makes the notches.
The stages are topology-preserving filters, so they can be swept every sample without zipper
noise, and the feedback around the chain is solved in the same sample rather than through a
delay, so the notches land exactly where the editor draws them. [`src/lfo.rs`](src/lfo.rs) is
the LFO and [`src/phaser.rs`](src/phaser.rs) the engine, each with its own tests. Nothing is
allocated on the audio thread.

Decisions behind the design, and the alternatives that were turned down, are recorded in
[`docs/adr/`](docs/adr). Check there before changing how something works. An ADR marked
`proposed` isn't built on `main` yet.

## Building

```sh
cargo xtask bundle phaser --release
```

This writes `target/bundled/OpenPhaser.vst3` and `OpenPhaser.clap`. On Windows, copy them to
`C:\Program Files\Common Files\VST3` and `C:\Program Files\Common Files\CLAP`, or use the
installer below.

Every push to `main` and every pull request is built for Windows, Linux and macOS (universal:
Apple Silicon and Intel) by `.github/workflows/build.yml`. The bundles are attached to each run
as artifacts. A pull request that only changes the website or documentation (`site/`, `docs/`,
`.claude/`, `.github/workflows/pages.yml` or any `.md` file) skips the build steps, so its
required checks pass at once.

The macOS build also has `OpenPhaser.component`, an Audio Unit for Logic, GarageBand and other
hosts that only load Audio Units. It's the CLAP wrapped with
[clap-wrapper](https://github.com/free-audio/clap-wrapper), with the CLAP inside it, so it works
on its own. To build it on a Mac, run `./au/build.sh` after
`cargo xtask bundle-universal phaser --release`. CI checks it with Apple's `auval`.

The macOS builds aren't signed, so macOS blocks them at first. After copying them to
`~/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/CLAP` and
`~/Library/Audio/Plug-Ins/Components`, clear the quarantine flag with
`xattr -dr com.apple.quarantine` on each bundle.

There's also a standalone app:

```sh
cargo run --release --bin phaser-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to process it. If
WASAPI complains about the buffer size, pass `--sample-rate` and `--period-size` to match the
interface, such as `--sample-rate 44100 --period-size 1024`. The standalone has no transport,
so a synced LFO runs at 120 BPM.

### Installing on Windows with the wizard

Download `open-phaser-<version>-windows-setup.exe` from the
[latest release](https://github.com/hamelatoire-plugins/open-phaser/releases/latest) and run
it. It asks for administrator rights, then has a checkbox for each format: VST3 goes to
`C:\Program Files\Common Files\VST3` and CLAP to `C:\Program Files\Common Files\CLAP`. Run it
again to update. The installer isn't signed, so SmartScreen may warn about it. Choose
"More info", then "Run anyway".

To build the installer yourself, install [Inno Setup](https://jrsoftware.org/isinfo.php) 6,
bundle the plugin, then run `installer/windows/build.ps1`:

```powershell
cargo xtask bundle phaser --release
./installer/windows/build.ps1
```

It writes the installer to `target/installer/`.

### Installing on macOS with the installer

Download `open-phaser-<version>-macos.pkg` from the
[latest release](https://github.com/hamelatoire-plugins/open-phaser/releases/latest) and open it.
Choose **Customize** to untick formats. The plugin (universal: Apple Silicon and Intel) goes to
`/Library/Audio/Plug-Ins/VST3`, `.../CLAP` and `.../Components` (the Audio Unit),
so the installer asks for an administrator password. Open a newer one to update.

The package isn't signed or notarized yet, so macOS refuses to open it at first:

- **macOS 15 Sequoia and later:** click **Done**, open **System Settings → Privacy & Security**,
  scroll down to the message about the package and click **Open Anyway**, then confirm with your
  password.
- **macOS 14 and earlier:** Control-click (or right-click) the package in Finder, choose
  **Open**, then **Open** again in the dialog.

Plugins installed by the package aren't quarantined, so they load without the `xattr` step the
zip needs. If you copied the plugin to `~/Library/Audio/Plug-Ins` before, delete that copy so
your host doesn't list it twice. macOS has no uninstaller for packages: to remove the plugin,
delete its bundles from the folders above, then forget its receipts:

```sh
pkgutil --pkgs | grep com.hamelatoire.open-phaser
sudo pkgutil --forget com.hamelatoire.open-phaser.vst3   # and .clap, .au
```

To build the package yourself on a Mac, bundle the plugin and the Audio Unit as above, then run
`./installer/macos/build.sh`. It writes the package to `target/installer/`. See
[ADR 0012](docs/adr/0012-macos-installer-with-pkgbuild.md).

### Installing on Linux with a package

Each release has a package for each distribution family, from the
[latest release](https://github.com/hamelatoire-plugins/open-phaser/releases/latest):

- Debian and Ubuntu: `open-phaser-<version>-linux-amd64.deb`, with `sudo apt install ./<file>`
- Fedora: `open-phaser-<version>-linux-x86_64.rpm`, with `sudo dnf install ./<file>`
- Arch: `open-phaser-<version>-linux-x86_64.pkg.tar.zst`, with `sudo pacman -U ./<file>`

The plugins go to `/usr/lib/vst3/OpenPhaser.vst3` and `/usr/lib/clap/OpenPhaser.clap`, where hosts
look by default. Installing needs root. Remove the plugin with the same package manager:
`sudo apt remove open-phaser`, `sudo dnf remove open-phaser` or `sudo pacman -R open-phaser`.

Without root, copy the bundles into `~/.vst3` and `~/.clap` from the zip instead. Then your host
may list the plugin twice if the package is installed too.

To build the packages yourself, bundle the plugin, then run `./installer/linux/build.sh`. It
builds whichever of `dpkg-deb`, `rpmbuild` and `makepkg` is installed, and writes to
`target/installer/`. Run `makepkg` as a normal user. See
[ADR 0015](docs/adr/0015-linux-packages.md).

## Tests

```sh
cargo test --lib
```

The tests check that mix 0 passes the input through bit for bit (even while the stage count
crossfades), that the chain on its own is an all-pass, that the notches sit where the formula
puts them and are complete at mix 50% whatever the feedback, that the drawn response matches
what the processing measures, that feedback compensation keeps the average level within 3 dB,
that the sweep is in octaves and clamped, that the Stereo control offsets the right channel,
that changing the stage count doesn't click, that it stays stable at maximum positive and
negative feedback, that nothing produces NaNs or denormals at extreme settings or from NaN and
infinite input, mono input, the synced rates and the phase locked to the song position, that
processing never allocates, and that every factory preset names real parameters within their
ranges, stays free of NaNs and is recognised by the menu until a knob moves. The user presets
are checked by their own tests in `src/user_presets.rs`: saving and loading round-trip, unknown
and missing parameters are handled, bad files are skipped, and names are made safe for file
names.

## Releases

To publish a [release](https://github.com/hamelatoire-plugins/open-phaser/releases), add a
label to the pull request before merging it:

| Label           | Example         |
| --------------- | --------------- |
| `release:patch` | 0.1.4 → 0.1.5   |
| `release:minor` | 0.1.4 → 0.2.0   |
| `release:major` | 0.1.4 → 1.0.0   |

A merge without one of these labels publishes nothing. The release has the VST3 and CLAP
bundles for Windows, Linux and macOS attached, the Audio Unit in the macOS zip, the Windows and macOS
installers, and the Linux packages (.deb, .rpm and Arch). To publish a specific version, push a tag such as `v0.2.0`. See
[ADR 0008](docs/adr/0008-release-label-on-the-pull-request.md).

After a release, run `/update-website` in Claude Code. The skill in
`.claude/skills/update-website/` compares the site in `site/` with what the release contains,
then opens a pull request for whatever is out of date.

## Licence

GPL-3.0-or-later; see `COPYING`.
