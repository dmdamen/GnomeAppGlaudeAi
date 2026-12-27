# Glaude.AI

claude.ai as a native GNOME app: the real site in a libadwaita window, dressed in your GNOME fonts,
colours and accent.

**Unofficial.** Not affiliated with or endorsed by Anthropic. Claude is a trademark of Anthropic.

![Light style](docs/screenshot-light.png)
![Dark style](docs/screenshot-dark.png)

(The screenshots show a demo page.)

## What it does
- One header bar with back, reload, new chat and a menu; the window size and zoom are remembered.
- Uses the GNOME interface and monospace fonts and accent colour. Light and dark follow GNOME when the
  site's own appearance setting is "System".
- Links to other sites open in your browser. Sign-in pages stay in the app, and the header bar names the
  host of any page that is not claude.ai.
- Downloads go to your Downloads folder, and notifications are native. The site has to ask before it can
  use the microphone.
- Native pages with a Retry button when you are offline or the page crashes.

| Keys | |
|---|---|
| Ctrl+N | New chat |
| Ctrl+R, F5 | Reload |
| Alt+Left | Back |
| Ctrl++, Ctrl+-, Ctrl+0 | Zoom |
| Ctrl+W, Ctrl+Q | Close |

Your sign-in is stored in `~/.local/share/glaude-ai`, readable only by you. "Sign Out and Clear Data" in
the menu removes it.

## How the styling works
`crates/glaude-ai-core/src/theme.rs` overrides the site's CSS variables and nothing else. If the site
changes them, the page falls back to its normal look and keeps working.

## Build, test, install
Everything is built in a podman container; nothing is installed on your machine except by `install`,
which needs GTK 4, libadwaita 1.7+ and WebKitGTK 6.0 (all part of Fedora Workstation).

```
./dev.sh check        # fmt, clippy, tests with 95% coverage, mutation tests on changes
./dev.sh run          # try it from the container
./dev.sh run-local    # build in the container, run on this machine
./dev.sh screenshots  # refresh docs/*.png
./dev.sh install      # into ~/.local; "uninstall" removes it
```

## License
GPL-2.0-only. See [LICENSE](LICENSE).
