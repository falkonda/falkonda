# Install and update

Falkonda runs on Windows 10 and 11 and on Linux, on 64-bit PCs. It costs nothing and needs no account. On Windows it is new and was hardly
tried on real computers so far. macOS has never been tried.

## Windows

1. Download [**Falkonda-Setup.exe**](https://github.com/falkonda/falkonda/releases/latest/download/Falkonda-Setup.exe) and open it.
2. Windows may say **Windows protected your PC**, because the file is not signed yet. Click **More info**, then **Run anyway**.
3. Click through the installer. It asks for no password. Two boxes are yours to choose: an icon on the desktop, and whether KiCad and
   STEP files open with Falkonda on a double click.
4. Falkonda is in the start menu from now on.

**Remove it:** open **Settings**, **Apps** in Windows and remove Falkonda there. Your projects stay.

## Linux

1. Download [**falkonda-linux.tar.xz**](https://github.com/falkonda/falkonda/releases/latest/download/falkonda-linux.tar.xz). It runs on
   systems from 2018 or newer.
2. Unpack it: right-click the file and choose **Extract here**.
3. Open the new folder and double-click **Install Falkonda**. It asks for no password.
4. Falkonda opens, and is in the app menu from now on. You can delete the folder and the download.

If nothing happens on the double click, right-click it and choose **Run as a program**.

**Remove it:** right-click Falkonda in the app menu and choose **Remove Falkonda**. Your projects stay. If you had Falkonda for circuit
boards alone before, the entry is called **Go back to the two programs before**, and brings it back.

## Do you have an older Falkonda?

Install the new one over it. Your projects and settings stay. Version 0.2.1 and older cannot renew themselves, nor can the program for
circuit boards alone up to 0.1.1, so this one time it takes a download by hand.

## New versions

Falkonda looks for a new version every few hours and fetches it while you work. Then the bar at the top shows **is ready** with the number of
the new version. Nothing changes until you say so.

1. Click it to read what is new.
2. Click **Restart into** the new version. Your project opens again, and you are asked first about a board that is not saved.

All of this is under **Settings**, **New versions**:

| | |
| --- | --- |
| Look for one now | **Look now** |
| Return to the version before | **Go back to**, with its number |
| Stop looking by itself | switch off **Get new versions automatically** |

If a new version does not open at all, the one before comes back by itself. Falkonda asks GitHub for the newest version and sends nothing
about you or your projects.

## In a terminal

The command `ecad` for circuit boards comes with it. Open a new terminal and type `ecad help`. If Linux does not find it, log out and in
once. `ecad upgrade` looks for a new version of Falkonda, `ecad upgrade --back` returns to the one before.

## Is the file the real one?

Each release has a list of checksums, `SHA256SUMS`. With GitHub's own command you can ask where the file was built:

```sh
gh attestation verify Falkonda-Setup.exe -R falkonda/falkonda
```

## If it does not start

Falkonda tries several ways to draw its window by itself. If none works, it says why and keeps that in a file:

| | |
| --- | --- |
| Windows | `%APPDATA%\ecad\problem.txt` |
| Linux | `~/.local/state/ecad/problem.txt` |

[Send it to us](https://github.com/falkonda/falkonda/issues/new) with a word on what you did. If it names `libxkbcommon-x11.so`, that
library is missing. On Ubuntu or Debian: `sudo apt install libxkbcommon-x11-0`.
