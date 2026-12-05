# Third-party notices

Karalume's own code is under the MIT License (see `LICENSE`). The executable also contains the third-party data, fonts and libraries listed below. Keep this file with any copy of the program you distribute, for example next to `karalume.exe` in a release zip.

Song lyrics, album art and song information are **not** part of Karalume. The app downloads them while it runs, from LRCLIB (https://lrclib.net) and the iTunes Search API. They belong to their respective authors and rights holders.

## Japanese dictionary: mecab-ipadic 2.7.0

Built into the executable by the `lindera` crate, to read Japanese lyrics for the pronunciation subtitles. Below is the notice that comes with it, unchanged:

```
===========================================================================
Lindera Morphological Analyzer
===========================================================================

This software includes a binary and/or source version of data from

  mecab-ipadic-2.7.0-20070801

which can be obtained from

  http://jaist.dl.sourceforge.net/project/mecab/mecab-ipadic/2.7.0-20070801/mecab-ipadic-2.7.0-20070801.tar.gz

===========================================================================
mecab-ipadic-2.7.0-20070801 Notice
===========================================================================

Nara Institute of Science and Technology (NAIST),
the copyright holders, disclaims all warranties with regard to this
software, including all implied warranties of merchantability and
fitness, in no event shall NAIST be liable for
any special, indirect or consequential damages or any damages
whatsoever resulting from loss of use, data or profits, whether in an
action of contract, negligence or other tortuous action, arising out
of or in connection with the use or performance of this software.

A large portion of the dictionary entries
originate from ICOT Free Software.  The following conditions for ICOT
Free Software applies to the current dictionary as well.

Each User may also freely distribute the Program, whether in its
original form or modified, to any third party or parties, PROVIDED
that the provisions of Section 3 ("NO WARRANTY") will ALWAYS appear
on, or be attached to, the Program, which is distributed substantially
in the same form as set out herein and that such intended
distribution, if actually made, will neither violate or otherwise
contravene any of the laws and regulations of the countries having
jurisdiction over the User or the intended distribution itself.

NO WARRANTY

The program was produced on an experimental basis in the course of the
research and development conducted during the project and is provided
to users as so produced on an experimental basis.  Accordingly, the
program is provided without any warranty whatsoever, whether express,
implied, statutory or otherwise.  The term "warranty" used herein
includes, but is not limited to, any warranty of the quality,
performance, merchantability and fitness for a particular purpose of
the program and the nonexistence of any infringement or violation of
any right of any third party.

Each user of the program will agree and understand, and be deemed to
have agreed and understood, that there is no warranty whatsoever for
the program and, accordingly, the entire risk arising from or
otherwise connected with the program is assumed by the user.

Therefore, neither ICOT, the copyright holder, or any other
organization that participated in or was otherwise related to the
development of the program and their respective officials, directors,
officers and other employees shall be held liable for any and all
damages, including, without limitation, general, special, incidental
and consequential damages, arising out of or otherwise in connection
with the use or inability to use the program or any product, material
or result produced or otherwise obtained by using the program,
regardless of whether they have been advised of, or otherwise had
knowledge of, the possibility of such damages at any time during the
project or thereafter.  Each user will be deemed to have agreed to the
foregoing by his or her commencement of use of the program.  The term
"use" as used herein includes, but is not limited to, the use,
modification, copying and distribution of the program and the
production of secondary products from the program.

In the case where the program, whether in its original form or
modified, was distributed or delivered to or received by a user from
any person, organization or entity other than ICOT, unless it makes or
grants independently of ICOT any specific warranty to the user in
writing, such person, organization or entity, will also be exempted
from and not be held liable to the user for any such damages as noted
above as far as the program is concerned.```

## Fonts

| Font | Files | Copyright | License |
|---|---|---|---|
| Bricolage Grotesque | `assets/fonts/Bricolage-ExtraBold.ttf` | Copyright 2022 The Bricolage Grotesque Project Authors (https://github.com/ateliertriay/bricolage) | SIL Open Font License 1.1, full text in `assets/fonts/OFL-BricolageGrotesque.txt` |
| Pixelify Sans | `assets/fonts/PixelifySans.ttf` | Copyright 2021 The Pixelify Sans Project Authors (https://github.com/eifetx/Pixelify-Sans) | SIL Open Font License 1.1, full text in `assets/fonts/OFL-PixelifySans.txt` |
| DM Sans | `assets/fonts/DMSans-Regular.ttf`, `DMSans-SemiBold.ttf`, `DMSans-Bold.ttf` | Copyright 2014 The DM Sans Project Authors (https://github.com/googlefonts/dm-fonts) | SIL Open Font License 1.1, full text in `assets/fonts/OFL-DMSans.txt` |
| Ubuntu, Hack, Noto Emoji, Emoji Icon Font | built in by egui (`epaint_default_fonts`) | Their respective authors | Ubuntu Font Licence 1.0, MIT, SIL OFL 1.1 |

The DM Sans and Bricolage Grotesque files are fixed-weight versions of the variable fonts from Google Fonts, cut with `fontTools varLib.instancer`; Pixelify Sans is the variable font as published on Google Fonts. None of the fonts has a Reserved Font Name.

Other fonts the app shows (Segoe UI, Georgia, Impact, Ink Free, Century Gothic, Yu Gothic, Malgun Gothic, Microsoft YaHei…) are **not** bundled. They are read from the user's own Windows installation.

## Scene artwork

The painted and pixel-art backgrounds of the fullscreen turntable scenes (`assets/scenes/*.jpg`, `assets/scenes/*.png`) were generated for Karalume with ElevenLabs image generation (GPT Image 2.6), and the café's photographic turntable (`assets/scenes/*-real*.webp`) and the night's Moon (`assets/scenes/moon.webp`) with ElevenLabs image generation (Seedream 5.5), under the publisher's ElevenLabs subscription, and are distributed as part of Karalume.

The night canopy (`assets/scenes/night-canopy.webp`) was generated for Karalume with OpenAI ImageGen.
The night turntable chassis (`assets/scenes/night-turntable.webp`) was generated for Karalume with ElevenLabs image generation (GPT Image 2.5 Sunburst).

## Rust libraries

The Rust libraries compiled into Karalume are under permissive licenses: MIT, Apache-2.0, ISC, Zlib, BSD, Unicode-3.0, BSL-1.0, CDLA-Permissive-2.0. Where a crate offers a choice of licenses, Karalume uses it under MIT or Apache-2.0.

| Crate | License | Source |
|---|---|---|
| eframe / egui | MIT OR Apache-2.0 | https://github.com/emilk/egui |
| windows | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| image | MIT OR Apache-2.0 | https://github.com/image-rs/image |
| ureq | MIT OR Apache-2.0 | https://github.com/algesten/ureq |
| serde, serde_json | MIT OR Apache-2.0 | https://github.com/serde-rs |
| lindera | MIT | https://github.com/lindera/lindera |
| wana_kana | MIT | https://github.com/PSeitz/wana_kana_rust |
| pinyin | MIT | https://github.com/mozillazg/rust-pinyin |
| any_ascii | ISC | https://github.com/anyascii/anyascii |
| urlencoding | MIT | https://github.com/kornelski/rust_urlencoding |

For a complete list with every license text, a tool such as `cargo-about` can generate one from `Cargo.lock`.

The night scene's quotes (`src/quotes.rs`) are short lines by authors whose works are in the public domain; the translations into English or Spanish were written for Karalume.
