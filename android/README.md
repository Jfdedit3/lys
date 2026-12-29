# Lys for Android

An early version of Lys for phones and tablets, from Android 11. Pages are displayed by the Chromium of the system,
[Android System WebView](https://play.google.com/store/apps/details?id=com.google.android.webview), 123 or later.

The app has two parts. The library, in Rust, decides: tabs, spaces, folders, settings, history, blocker. Most of it comes
from `../linux/src/` and `../src/`, from the same files as the other versions. The app, in Kotlin, tells it what happens
and follows its orders. The settings and the lists are the pages of the other versions, in web views of their own.

## Build

You need [Rust](https://rustup.rs) with the targets `aarch64-linux-android`, `armv7-linux-androideabi` and
`x86_64-linux-android`, Java 17 or later, Gradle 8.14, and the Android SDK in `ANDROID_HOME`, with its NDK and its platform 36.

```
cargo test
./build.sh debug
adb install app/build/outputs/apk/debug/app-debug.apk
```

`tests/phone.py` uses the app on a phone or an emulator, and takes pictures. It takes Lys out of it first, with all that it
holds:

```
python3 tests/phone.py app/build/outputs/apk/debug/app-debug.apk /tmp/pictures fr.lys.browser.debug
```

## Release

The version is the one of `Cargo.toml`. It has nothing to do with the versions of Windows and Linux: its releases have
names such as `android-v0.1.0`, and are never the latest one of the repository, which is where Lys looks for new versions
on Windows.

To release, change it and start CI by hand with `android` ticked. CI signs the app with `UPDATE_KEY`, as the installer for
Windows: `sign.sh` makes the certificate out of the key. Android refuses to update an app with one that has another
certificate, so the key must never change.

## Layout

| Path | Contents |
| --- | --- |
| `src/lib.rs` | What the app can call |
| `src/engine.rs` | Events and orders, and the parts of the engine that the shared code holds |
| `src/window.rs` | What the app shows around the page |
| `src/site.rs` | What Windows does with sites: player, passwords, reading, translation, permissions, locked spaces, new versions |
| `src/desktop.rs`, `src/bridge.rs` | The phone, and the pages of Lys |
| `strings.json` | Texts that only Android has |
| `app/src/main/java/.../MainActivity.kt` | Follows the orders |
| `app/src/main/java/.../Page.kt` | A tab, and the filter of its requests |
| `app/src/main/java/.../Look.kt` | Bars, menus and panels |
| `app/src/main/java/.../Downloads.kt`, `Asks.kt` | Downloads, and what sites ask for |
| `app/src/main/java/.../Secrets.kt` | Key of the passwords, and the finger of the user |
| `app/src/main/java/.../Voices.kt`, `Updates.kt` | Voices of the phone, and new versions |
| `app/src/main/assets/icons.ttf` | `../linux/assets/icons.woff2`, in the format that Android reads |

Sites never share a web view with a page of Lys, and only the latter can talk to the library.

## Not there yet

- Split views, glances, live folders, profiles, favorites of a space, writing on PDF files, addresses of another DNS or proxy
- Account and sync, which wait for the server on Windows too
- What goes away when Lys closes goes when it starts again, as Android does not tell when an app closes

A web view has neither extensions nor notifications of sites.
