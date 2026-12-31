# Install

Circuit boards are a part of Falkonda. How to install it, get new versions, go back or remove it stands in
[Install and update](https://github.com/falkonda/falkonda/blob/main/docs/guide/install.md).

## Without a window

For servers and computers without a screen there is the command `ecad` alone. It needs no graphics card and no
installation: unpack it and type `./ecad help` (on Windows `.\ecad.exe help`). It does not renew itself: for a new version,
download it again.

- [**For Linux**](https://github.com/falkonda/falkonda/releases/latest/download/ecad-headless-linux.tar.xz)
- [**For Windows**](https://github.com/falkonda/falkonda/releases/latest/download/ecad-headless-windows.zip)

## Build it yourself

This builds circuit boards alone, without the 3D parts. You need [Rust](https://rustup.rs) 1.95 or newer. On Windows, let it
install Microsoft's build tools when it asks, and type the lines below in Git Bash. On Ubuntu or Debian you need these packages
too:

```sh
sudo apt install build-essential pkg-config libasound2-dev
```

Then, in about 10 minutes on 4 cores:

```sh
git clone https://github.com/falkonda/falkonda
cd falkonda/ecad
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo build --release -p ecad-app -p ecad-cli
target/release/ecad-app
```

Without the `export` line the build takes much longer. For the command `ecad` in this terminal:

```sh
export PATH="$PWD/target/release:$PATH"
```

## If it does not start

It says why, and keeps that in a file: `~/.local/state/ecad/problem.txt` on Linux, `%APPDATA%\ecad\problem.txt` on
Windows.
[Send it to us](https://github.com/falkonda/falkonda/issues/new/choose) with a word on what you did.

If it names `libxkbcommon-x11.so`, that library is missing. On Ubuntu or Debian:
`sudo apt install libxkbcommon-x11-0`.
