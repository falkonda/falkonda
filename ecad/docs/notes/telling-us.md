# Telling us about problems

- **What:** *Report a problem* (search, *Help*, *About*) and the question after a fault open the form of falkonda/falkonda on GitHub, filled in.
  The program sends nothing itself, and shows word for word what goes along. No server.
- **Where:** `ecad-tell` makes the address (`Letter`), and takes private things out of a report (`clean`, `shorter`). `start.rs` asks after the
  window ended by a fault or could not open; the file `problem.txt` on the disk keeps everything. The CAD app has a page for it (`tells.rs` there).
- **Shown is what goes:** `Letter::along` reads the texts back out of the address, so a cut that the length needs is seen too.
- **How long:** 1,900 letters on Windows, 6,000 elsewhere. Windows and GitHub may refuse longer addresses. Whole lines are left out at the end.
- **Taken out:** everything in quotation marks, paths and names of files with the rest or the whole of their line (such names have spaces), the
  names of the user and computer. A place in our source stays without the folders before it. A new kind of file needs its ending in `ENDINGS`.
- The names of the fields are those in `.github/ISSUE_TEMPLATE` of falkonda/falkonda. Change both together.
- A page of the web opens on Windows through `rundll32`; the file manager opens a folder instead if the address has a "?" in it (`desk::show`).
- **Not tried:** the question on a real Windows and Mac, and the length there.

## Usage numbers

- **Switched off for everybody:** `ecad_count::ADDRESS` is empty, so the page with the switch does not show and nothing is counted. It goes
  online only after a clear go, and when a public privacy page names who is responsible and how to reach them.
- **Rules:** starts off; no number that stands for a person or computer; no design, name of a file or text. `Show what is sent` shows the
  message itself. A no deletes what was not sent yet. Without a yes no file is written.
- **Where:** `ecad-count` counts into `counts/days.json` of the CAD app's data folder, shared by all windows, and sends each day once it is over.
  Only names that stand in the program can be counted (`tool(&'static str)`). The switch is in the settings of the CAD app (`counts.rs` there), as
  the board window comes only inside of it. The hook of the CAD app for panics counts faults of both.
- **Server:** [`counter/`](../../../counter/README.md), sums only.
- **To try it:** `FALKONDA_COUNT_TO=http://127.0.0.1:8799/` and the server on the own computer. Tried on Linux from the real window to the sums.
