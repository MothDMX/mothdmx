# Vendored for the web big screen

`three-0.186.1.min.js`: [three.js](https://threejs.org) 0.186.1 (MIT licence, Copyright 2010-2026 Three.js Authors),
bundled with only the parts `static/bigscreen.js` uses (an esbuild bundle of the named imports)
from the npm packages `three@0.186.1` (integrity sha512-blFeqb49wRCSGUGj7gtpfnSGHy2lwDk94RhUmS1c/hTby70kvChbWpkJ4Pm1390LqzzvTmzgXKHPEafJwCb8jA==)
and `esbuild@0.28.2`. It is served by MothDMX itself (`/vendor/...`, gzipped by `build.rs`), so the big screen works
without the internet and never loads code from anywhere else.
