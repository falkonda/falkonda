# README, website, user guide, downloads

- State 2026-12-31. The README shows first and tells second: banner, moving picture, one picture for each job, a chart.
  The long list of what works is `docs/what-works.md`.
- The website is a start page and the user guide. `cargo run -p xtask -- site` makes it in `target/site/html`, with
  Zola 0.23.0 (pages) and Pagefind 1.6.0 (search) in the PATH; `--base http://localhost:PORT` to look at it with a
  local server. The look is ours, by hand, in `site/`: no theme, no framework, nothing loaded from other servers.
- The guide's text stays where GitHub shows it: circuit boards in `docs/guide/`, 3D parts in `../cad/docs/guide/`, both together in
  `../docs/guide/`. `crates/xtask/src/site.rs` copies it and points its links at the website; the menu is `docs/SUMMARY.md`. A page
  needs a line there. Two pages with the same file name: the later one gets `3d-` or `boards-` in front of its address.
- For searches: each page has a title, a description (the first text on it, whole sentences), its own address (`canonical`) and what
  shows when somebody shares it (`site/templates/about.html`). The shared picture is `site/static/share.jpg`, 1200 x 630, cut from the banner:
  not every program shows a WebP there. What the start page tells search engines about the program stands in `index.html` as JSON.
- Pages for one question, such as an autorouter for KiCad, are Markdown files in `site/content/` with `title`, `description` and a short
  `menu` under `[extra]`. They take `page.html`, and the foot of every page links to them. They say only what the released version can do:
  look through them at each release.
- `google` and `bing` in `site/config.toml` take the text with which their webmaster tools check whose website it is.
- The website compares each page about 3D parts (`cad/docs`) with the newest tag `v*` and writes "This comes with the version after ..." at new pages and new
  sections (`marked` in `site.rs`). So nobody has to write or take away that line by hand for a whole page or a `##` section; smaller
  things such as one row of a table still need it, and so do the guides of `ecad/docs`, which were written anew after 0.8.1. After a release start the workflow `website` once, so that the lines go.
- The workflow `website.yml` builds it on each pull request that touches it, and publishes it once GitHub Pages is
  switched on for the repository (Settings, Pages, Source: GitHub Actions).
- The start page shows one board in four states, wiped over each other while scrolling (`site/static/board/`, all of
  the same size and cut). On phones, without scripts and with reduced motion each step has its own picture.
- The address of the website and of the repository stand in `site/config.toml` only. The website of an old address is
  not forwarded by GitHub, so it goes online only after a planned move.
- The numbers on the start page are those of the README: change both.
- `ecad_app::manual::PAGES` hands the guides to the combined Falkonda, which shows them in its window (`F1`). They come
  with that program's version of this repository. A new guide has to be named there, a test sees to it.
- When a key, a name in the job lists (`jobs.rs`) or a command changes, change the guide in the same pull request.
- Tests of `manual.rs` look for every button (`**bold**`), every menu name (`*Place → …*`) and every key of the guides in
  the window. A renamed one needs its guide changed in the same pull request. Bold text that is no button ends in a mark.

## Pictures and films

One look for all guides, boards and 3D parts alike:

- **Theme:** dark, as the window comes (`Graphite`), the default size of letters, English. No desktop around it, no names of people or folders.
- **Piece:** 960 x 600 points, mostly the whole window. Where its panels need more room, a window of 1240 x 600 of which 960 are cut out. It is 16:10, taken at scale 2 and made smaller to 1440 x 900 pixels. In a column of 720 points everything
  in it is then readable. Take what the text is about, not the whole window: a panel with the piece of the board it speaks of. A window of
  1280 x 800 points or less fits its panels closely around it. A still may be another shape, but is 1440 pixels wide too.
- **Film:** 4 to 12 s, 30 pictures a second, one job from the first click to the result. Half a second of rest at the beginning, one to two at the
  end, as it starts anew by itself. The pointer shows as a white arrow with a ring at each click. No sound, no words laid over it: what to press
  stands in the text. What was sped up says so in its caption.
- **Files:** `NAME.mp4` (H.264, crf 24, `faststart`, below 500 KB), `NAME-still.webp` (the last picture, as it shows the result, shown until it plays) and `NAME.webp`
  (moving, 960 x 600, 12 pictures a second, for GitHub, which plays no films). The page names only `NAME.webp`: `site.rs` puts the film in its
  place. A still is only `NAME.webp`, quality 86, below 150 KB.
- **On the page:** each page begins with a picture or a film of what one gets. Then one for each job, right below its heading, before the words. The text in the
  brackets says what is to be seen, for those who can't see it.
- **Frame:** none in the file. Round corners and the thin edge come from the website.

`docs/pictures/scenes.txt` has the steps of each one. `cargo build --release -p ecad-app --example shot`, then
`cargo run -p xtask --features pictures -- pictures BOARDS [NAME...]` makes them anew, all in a few minutes. `BOARDS` is a folder with the projects that the scenes name. The steps `film`,
`cut`, `glide`, `glide-to` and `drag` of the example `shot` record the window.

Traps:

- The moving WebP is made by `moving.rs`: only blocks that changed are sent, always against the picture they were sent from. ffmpeg's own leaves ghosts.
- A film with a running simulation is recorded alone, with nothing else on the machine: it runs in real time, and under load it stands still.
- Look at each film after it was made (a sheet of six of its pictures is enough). A renamed button leaves a film in which nothing happens, and no error.
- A film that ends on an empty page or a closed dialog has a line `still 7` in its scene: the still is then from second 7.
- What a browser shows, such as `soldering-page`, is recorded by hand with its own means and handed over: `xtask pictures film FILE NAME`.

The older ones:

- The banner exists for light and dark pages: the board placed, routed, from above in 3D (`shot3d` with `flat`) and in the
  colours of its warmth, each cut at the same place. The page of the organization has the same without the logo, since
  GitHub shows the logo beside it.
- The film at the top is one run of "Place and route in one go", a picture every 2 s (`sleep 2 save`), then the board, 3D and
  the running board (`live`), joined by `ffmpeg` as a GIF: 1200 x 750, one palette, no dithering, about 1 MB. Moving WebP leaves
  ghosts of earlier pictures. The time in its caption is what `whole` prints. The layouts need about 2.5 minutes until
  the last one is there.
- `board-running.webp` is still used by the start page of the website, which has its own pictures and numbers.
- A changed picture gets a new name. GitHub shows the old one from its cache otherwise.
- No boards of private people, and nothing that a reader could take for a measured or certified product.

## How a guide is written

- A guide is a tutorial: what one gets, then the job in numbered steps, each with its film, then how, **when you need it** and why, then what comes next. One page is one job.
- `way-of-a-board.md` shows how the pages fit together, and when to go back. The order of the menu is the order of the work.
- Commands stand at the end of a page, below "As a command". Lines of at most 82 characters: a longer explanation stands above its command.
- `all-tools.md` names each tool of the window and `commands.md` each command. The test `every_tool_and_command_is_in_a_guide` says what is missing.
- **What the released version can not do yet** has the line `*Comes after 0.8.1.*` below its heading, or `*After 0.8.1*` at the end of a row of
  a table, with the number of the last version that lacks it. The website shows both as a small mark. When the version after that one is out: `grep -rn "0.8.0" docs/guide` and take them away.
- The first page of the website shows a card for each page: the words come from the tables of `../docs/guide/README.md`, the picture is the first one of the page.

## Downloads

What people install is made by the whole Falkonda, one folder up. Each of its releases has the command alone too, for computers without a
screen: `ecad-headless-linux.tar.xz` and `ecad-headless-windows.zip`, always under the same names, as the guide links to the newest one.
`cargo run -p xtask -- linux-headless` and `windows-headless` make them; `linux-download` and `windows-download` make the window alone too, which
is not published any more. `ecad-cli` holds no code for windows, graphics cards or sound, its test `headless` sees to
that. It draws pictures on the processor (`ecad_render::image`); a test compares them with those of the card. The window
and the command are built one after the other, as Cargo gives both the features of either if they are built together.

## Notices of others

`NOTICES.txt` names everybody whose work is in the program. The downloads carry it, the window shows it (About,
"Notices of others", `notices.rs`), and `ecad notices` prints it.

- After a change of packages, or of data or fonts of others: `cargo run -p xtask -- notices`. A test of `xtask` fails
  while it is out of date, when a package has no licence text, or when nobody said whose a file is
  (`crates/xtask/src/notices.rs`).
- Files made from KiCad's source say so in their first line. The same test fails if one that says "Port of" a thing
  of KiCad lacks it. `crates/xtask/notices/kicad.txt` holds the copyright lines of the parts of KiCad that were ported,
  taken from its source of 2026-12-26. Whoever ports from another part adds its lines.
- Curves, triangles and the search in areas came to KiCad from others, see `kicad-shapes.txt`.
- Texts missing in eight packages were taken from the current state of their repositories, not from the exact version.
- The website's fonts have their licences beside them, in `site/static/fonts`.
