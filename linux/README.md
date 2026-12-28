# Lys for Linux

An early version of Lys for Debian and Ubuntu. Pages are displayed by Chromium, through
[CEF](https://github.com/chromiumembedded/cef), and the window is drawn with its Views toolkit.

It is a crate of its own, so that the Windows version keeps its dependencies. The parts of `src/` that do not depend on
the system are compiled here too, from the same files: filters, saved data, translations, links and colors. The profile
has the same format, and what this version does not use in it is left as it is.

## Build

You need [Rust](https://rustup.rs) and these packages:

```
sudo apt install build-essential cmake ninja-build pkg-config libnss3-dev libgtk-3-dev libasound2-dev libcups2-dev
```

```
cd linux
export CEF_PATH="$HOME/.local/share/cef"
cargo run -- --profile /tmp/lys-test
cargo test
```

The first build downloads CEF, about 350 MB, and unpacks more than 1 GB. `CEF_PATH` keeps it for the next ones.

Where the kernel does not let programs isolate themselves, as on Ubuntu 23.10 and later, a copy that is not installed
stops at once with a message about the sandbox. To develop only, add `--no-sandbox`. The package does not need it.

## Package

```
./package.sh
sudo apt install ./target/lys_*.deb
```

The package works on the version of the system where it was built and on the later ones. CI builds it on Ubuntu 22.04.

Data is stored in `~/.local/share/Lys`.

## Layout

| Path | Contents |
| --- | --- |
| `src/engine.rs` | Everything that talks to Chromium about the pages |
| `src/app.rs` | The state of Lys, its commands and its shortcuts |
| `src/app/window.rs` | The window, its toolbar and the strips above the page |
| `src/app/tabs.rs` | Tabs, folders, spaces and the sidebar |
| `src/app/pages.rs` | What the pages of Lys show and ask for |
| `src/bridge.rs` | `lys://`, the address of these pages, and their messages. Sites can neither open nor read it |
| `pages/` | The sidebar and the new tab page. The other pages come from `../pages` |
| `icons.py` | Makes `assets/icons.woff2`, with the icons that Windows has in its own font |
| `src/desktop.rs` | Folders, language and downloads, in the place of `src/desktop.rs` on Windows |
| `src/crypto.rs` | Encryption, in the place of `src/crypto.rs` on Windows |
| `package.sh` | Makes the `.deb` |
| `licenses.py` | Collects the licenses of the dependencies for the package |

Two rules of CEF shape the code:

- A window can only hold one page of the Chrome style, so all of them have the Alloy style. It comes without the parts of
  Chrome that go around a page: extensions, permission prompts, find bar, saved passwords.
- CEF calls back in the middle of its own functions. Handlers only post an `Event`, and `App` runs later.

## Not there yet

- Split views, private windows, profiles
- Passwords, extensions, sync, import from other browsers
- Rules of the lists about any class or id, which need an answer from Lys to `pages/guard.js`
- Video player, reading mode, translation, screenshots
- New versions: the package has to be installed again by hand
- The automatic theme is read when Lys starts, and closing Lys stops the downloads without a question
