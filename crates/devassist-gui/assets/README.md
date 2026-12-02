# Assets of the window

Everything here is built into the program with `include_bytes!` (see `src/assets.rs`). All downloads were made on 2026-11-25.

## Fonts (`fonts/`)

### Barlow Tabular Regular and Medium (`BarlowTabular-Regular.ttf`, `BarlowTabular-Medium.ttf`)

Modified copies of Barlow, under the SIL Open Font License 1.1 (`OFL.txt`, copyright 2017 The Barlow Project Authors,
https://github.com/jpt/barlow). The licence declares no Reserved Font Name.

Originals (not shipped, removed from the repository):

| File | Source | SHA-256 | Size |
| --- | --- | --- | --- |
| `Barlow-Regular.ttf` | https://raw.githubusercontent.com/google/fonts/main/ofl/barlow/Barlow-Regular.ttf (branch `main`; the last commit touching it is `89f5431ff0db41bd2fe3f7ba21a723a01622428b`, 2018-12-05) | `95aa02c7c43096e0dd44d787ba6216864a67157e402adab59b35572e0c1577ea` | 104068 |
| `Barlow-Medium.ttf` | https://raw.githubusercontent.com/google/fonts/main/ofl/barlow/Barlow-Medium.ttf (same) | `f8906f762cb73dca441da034bc363b2d8e2e68bc10d5c05e58717646c20cc4b4` | 103536 |

What was changed, and only this: the cmap entries for U+0030 to U+0039 point at the font's own tabular figures
(the glyphs of its GSUB `tnum` feature, `zero.tf` to `nine.tf`), so every digit has the same width in egui, which does
not apply OpenType features; and the family is renamed from "Barlow" to "Barlow Tabular" (name IDs 1, 3, 4, 6, 16;
PostScript name `BarlowTabular-...`).

To reproduce (fonttools 4.68.0, in a scratch virtual environment):

```
python make-tabular.py Barlow-Regular.ttf BarlowTabular-Regular.ttf
python make-tabular.py Barlow-Medium.ttf BarlowTabular-Medium.ttf
```

| Shipped file | SHA-256 | Size |
| --- | --- | --- |
| `BarlowTabular-Regular.ttf` | `f35fc31702c3ddefb140298d1569c46681a65d19f2f90b87f58dc92ddf8724f0` | 103464 |
| `BarlowTabular-Medium.ttf` | `5eeb910bcd531a446b1fab699b413a6ad9fe3f659fbaa855caf6fd5ef87e4565` | 102904 |
| `OFL.txt` | `186d750eb496a4c17a76385f82be6aea2ac1cf2de074a811d63786cf374ea73f` | 4377 |
| `make-tabular.py` | `ad68b478d18aced7e74c408935ebeed17ae500ee24863a9ceee6ac12c52e083e` | 2215 |

### Lucide icons (`lucide.ttf`, `LUCIDE-LICENSE.txt`)

From the npm package `lucide-static` version **1.80.0** (the `latest` tag on 2026-11-25), via
`https://unpkg.com/lucide-static@1.80.0/font/lucide.ttf` and `.../LICENSE`; code points from `.../font/info.json`
(not stored). The version was found with one plain GET to `https://registry.npmjs.org/lucide-static`. Licence: ISC.

| File | SHA-256 | Size |
| --- | --- | --- |
| `lucide.ttf` | `4067ac045c28dd64c23131a119ffd8a3531ff7dffc34a6cd3edb66e26b5828fe` | 1032408 |
| `LUCIDE-LICENSE.txt` | `b495047bd93a9b06913511076f504daba17d5bbeb3e0650f3bb53a4220329c57` | 3208 |

The code points of the icons added for the repositories table were read on 2026-11-25 from
`https://unpkg.com/lucide-static@1.80.0/font/info.json` (version 1.80.0, the `encodedCode` of each name; the list is
not stored). The file is long, so it was read in four successive parts of that one URL. Its `house` (`e0f5`) and
`folder-git-2` (`e40a`) agree with `src/assets.rs`.

| Name | Code point | Name | Code point |
| --- | --- | --- | --- |
| `git-branch` | `e0e2` | `arrow-up-down` | `e37d` |
| `git-pull-request` | `e0e5` | `check` | `e06c` |
| `git-merge` | `e0e4` | `ellipsis` | `e0b6` |
| `git-pull-request-closed` | `e35a` | `triangle-alert` | `e193` |
| `eye` | `e0ba` | `loader-circle` | `e10a` |
| `chevron-down` | `e06d` | `rotate-cw` | `e149` |
| `chevron-right` | `e06f` | `clock` | `e087` |
| `arrow-up` | `e04a` | `arrow-down` | `e042` |

`group` (`e464`, the group dialog's field) was read on 2026-11-25 from the bundled `lucide.ttf` itself: its `post`
table names the glyph `group` and its `cmap` maps `e464` to it; the same reading gives `folder-git-2` as `e40a`.

The row menu's icons were read on 2026-11-26 the same way, from the bundled `lucide.ttf` (its `post` glyph names and
its format 4 `cmap`, read with a short script of the standard library; nothing was downloaded). The same reading
gives `group` as `e464`, `eye` as `e0ba` and `git-pull-request` as `e0e5`, as `src/assets.rs` has them.

| Name | Code point |
| --- | --- |
| `arrow-down-to-line` | `e455` |
| `folder-open` | `e247` |
| `external-link` | `e0b9` |
| `copy` | `e09e` |
| `trash-2` | `e18e` (the font maps `e18d`, Lucide's `trash`, to the same glyph) |

The folder field's icon, `folder` (`e0d7`, the design's `field(…, { iconName: "folder" })`), was read on 2026-11-26 the
same way from the bundled `lucide.ttf`, with a short script of the standard library; nothing was downloaded. The same
reading gives `folder-open` as `e247`, `folder-git-2` as `e40a` and `search` as `e151`, as `src/assets.rs` has them.

The top row's icons, `folder-input` (`e334`, "Import") and `plus` (`e13d`, "Add repository"), were read on 2026-11-26
the same way from the bundled `lucide.ttf`, with a short script of the standard library; nothing was downloaded. The
same reading gives `folder` as `e0d7`, `group` as `e464` and `arrow-down-to-line` as `e455`, as `src/assets.rs` has
them.

The Move dialog's icons, `arrow-right` (`e049`, between a checkout's folder and where it goes) and `hard-drive` (`e0ed`,
the note on another drive), were read on 2026-11-26 the same way from the bundled `lucide.ttf` (its `post` glyph names
and its format 4 `cmap`), with a short script of the standard library; nothing was downloaded. The same reading gives
`folder` as `e0d7`, `folder-git-2` as `e40a` and `plus` as `e13d`, as `src/assets.rs` has them.

The Push dialog's address field icon, `link` (`e102`, the design's `field(…, { iconName: "link" })`), was read on
2026-11-26 the same way from the bundled `lucide.ttf` (its `post` glyph names and its format 4 `cmap`), with a short
script of the standard library; nothing was downloaded. The same reading gives `check` as `e06c` and `x` as `e1b2`
(the font also maps the letter `x`, `0x78`, to it), as `src/assets.rs` has them; the Push dialog's facts use those two.

The Migrate line of the row's menu and its side menu's icons, `truck` (`e194`, "Migrate"), `folder-output` (`e337`,
"Move to another folder…") and `cloud-upload` (`e091`, "Push to another service…"), were read on 2026-11-26 the same
way from the bundled `lucide.ttf` (its `post` glyph names and its format 4 `cmap`), with a short script of the standard
library; nothing was downloaded. The same reading gives `chevron-right` as `e06f` (the Migrate line's chevron),
`link` as `e102`, `group` as `e464` and `folder` as `e0d7`, as `src/assets.rs` has them.

The forks screen's icons, `arrow-left` (`e048`, the round button back to the repositories) and `cloud-off` (`e08d`, a
fork gone from GitHub), were read on 2026-11-27 the same way from the bundled `lucide.ttf` (its `post` glyph names and
its format 4 `cmap`), with a short script of the standard library; nothing was downloaded. The same reading gives
`folder` as `e0d7` and `arrow-down` as `e042`, as `src/assets.rs` has them.

The fetch dialog's icon, `pause` (`e12e`, before the sentence that says the fetch of forks pauses), was read on
2026-11-27 the same way from the bundled `lucide.ttf` (its `post` glyph names and its format 4 `cmap`), with a short
script of the standard library; nothing was downloaded. The same reading gives `folder` as `e0d7`, `arrow-left` as
`e048` and `cloud-off` as `e08d`, as `src/assets.rs` has them.

The row menu's three fork lines' icons, `git-fork` (`e28d`, "Show the forks", also the top row's "Update all forks"),
`copy-plus` (`e3fd`, "Clone the forks") and `refresh-cw` (`e145`, "Update the forks of all repositories"), were read on
2026-11-27 the same way from the bundled `lucide.ttf` (its `post` glyph names and its format 4 `cmap`), with a short
script of the standard library; nothing was downloaded. The same reading gives `folder` as `e0d7` and `arrow-left` as
`e048`, as `src/assets.rs` has them.

The Settings dialog's two icons, `palette` (`e1dd`, the Appearance category) and `file-cog` (`e316`, "Open the settings
file"), were read on 2026-12-02 the same way from the bundled `lucide.ttf` (its `post` glyph names and its format 4
`cmap`), with a short script of the standard library; nothing was downloaded. The font names the second glyph
`file-cog-2`, Lucide's older name for `file-cog`. The same reading gives `settings` as `e154`, `x` as `e1b2` and
`git-fork` as `e28d`, as `src/assets.rs` has them.

The GitHub settings' three icons, `circle-check` (`e226`, "Working" in the sign-in panel), `user` (`e19f`, the sign-in
panel's avatar when nobody is signed in, and the Accounts field) and `circle-alert` (`e077`, the avatar when GitHub could
not be asked), were read on 2026-12-02 the same way from the bundled `lucide.ttf` (its `post` glyph names and its format
4 `cmap`), with a short script of the standard library; nothing was downloaded. The font names them by Lucide's older
names, `check-circle-2` and `alert-circle`. The same reading gives `plus` as `e13d`, `palette` as `e1dd` and `file-cog`
as `e316`, as `src/assets.rs` has them.

## Backdrops (`backdrops/`)

JPEG, quality 88, 1440 by 900, converted from the PNGs in `docs/design/glass/backdrops/` (the conversion script is not kept):
`alpine-lake-sunrise` to `lake`, `sea-coast-midday` to `midday`, `oak-hills-golden-hour` to `golden`,
`fjord-blue-hour` to `dusk`, `desert-night` to `night`, `beech-forest-foggy-morning` to `forest`.
All stayed at quality 88 (each under 600 KB).

| File | SHA-256 | Size |
| --- | --- | --- |
| `lake.jpg` | `eb949ae48e450f5791e3e10202407459977111283b0847393283b77054c1b7c5` | 200552 |
| `midday.jpg` | `c83c915ff68366911c6ad69a0f02c58849737fa0716401bf48528f09864b9e1e` | 265993 |
| `golden.jpg` | `288d751ddd8a2cc35f573be75b754ba22cfcce3dd6d675c07bf437c64817e7a9` | 222068 |
| `dusk.jpg` | `1b97dcfe1b1f2d813f809e28804becd8e59158adaeaae6374abc8ee8ecc2b3bd` | 128539 |
| `night.jpg` | `5dfa17d33e0cbb5eae9f557cbd21dc5dd4ab0ba7fcce215459b82c192537cada` | 222985 |
| `forest.jpg` | `e5a9c4be314aa53ba4d82cdec511474faf791a4026f12c7457d373a80fe83825` | 281822 |
