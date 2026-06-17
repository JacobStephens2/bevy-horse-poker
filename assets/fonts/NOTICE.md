# Bundled font

`DejaVuSans.ttf` is part of the **DejaVu Fonts** project, released under a
free/permissive license (Bitstream Vera + DejaVu changes) that explicitly
permits redistribution and bundling in software.

Source: https://dejavu-fonts.github.io/  ·  License: https://dejavu-fonts.github.io/License.html

It is embedded at compile time (see `src/lib.rs`) so card-suit glyphs (♠♥♦♣)
and dashes render on every platform; Bevy's built-in font lacks them.
