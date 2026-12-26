# Building from source

You need Rust. The exact version is pinned in `rust-toolchain.toml`, and
`rustup` installs it on the first build.

```sh
git clone https://github.com/Invalidity/BattleBook.git
cd BattleBook
cargo run --release -p battlebook
```

The first build compiles GPUI and takes several minutes. Later builds take
seconds.

## Windows

1. Install the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
   with the **Desktop development with C++** workload. It brings the MSVC
   compiler, the Windows SDK and the resource compiler that puts the icon
   into the exe.
2. Install Rust with [rustup](https://rustup.rs) (`rustup-init.exe`, default
   `x86_64-pc-windows-msvc` host).
3. In a new terminal, from the repository folder:
   ```powershell
   cargo run --release -p battlebook
   ```

Add `--features live` for Record session and the overlay, as the release
builds have.

The finished exe is `target\release\battlebook.exe`; you can copy it anywhere.

## Linux

Install the X11, Wayland and Vulkan development packages first (Ubuntu names):

```sh
sudo apt install libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libx11-xcb-dev libxcb1-dev libvulkan-dev libfontconfig-dev libfreetype-dev
```

## Loading your own Ultra data

Pass a path to use your own copy of `ultras.yaml` instead of the one built
into the app:

```sh
cargo run --release -p battlebook -- data/ultras.yaml
```

The file is checked the same way as the bundled one. If it fails the check,
the window shows the file's path and every problem found, and the app loads
nothing else.

![The error window after loading a file with the wrong schema version](../img/load-error-linux.png)

## Tests

```sh
cargo test --workspace
```

The window test runs on GPUI's headless test platform, so it needs no
display. CI runs formatting, clippy and the tests on Windows and Linux for
every push.
