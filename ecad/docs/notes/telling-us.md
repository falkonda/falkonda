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
- **Not built:** usage numbers. Nothing is counted or sent.
