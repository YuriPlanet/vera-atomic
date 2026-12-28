# Provenance

The read-only Base64, LZO1X and LCW decoders in `src/base64.rs`, `src/lzo.rs`, and `src/lcw.rs` are modified from VERA20K, commit `2b49b6823e1c627791533f2c183bc63c14ee5458`, copyright its upstream authors, including Halvor Nikolai Rusten. They are distributed under GPL version 3 with the upstream section 7 provenance and trademark terms. The upstream license and legal terms are preserved in `../engine-assets/LICENSE-GPL` and `../engine-assets/LEGAL.md`. This is an unofficial extraction, not an official VERA20K build. Encoding routines were omitted. No game data is included.

## Local Anytown verification

Set `VERA_ASSET_ROOT` to a local game directory and run the retail map regression.

```powershell
cargo test --locked -p engine-client --no-default-features --features app --lib retail_anytown_raw_records -- --ignored --nocapture
```

`multimd.mix/XMP03T4.MAP` produced 10,286 playable cells, 8,841 GroundTrack-passable cells and 8,809 cells in its largest connected component. The earlier map encoding produced fingerprint `9ac8cea222741b15`. Commit `3b07453f2a41f930d6afff0ec6942c0a7abb2e1a` added land type to the fingerprint and recorded `742af7f722e21092`. S3-0e added ramp codes to the fingerprint. The local installed map then produced `1af9ed74bfc7dbce`, with 10,286 playable cells and a largest connected component of 8,809 cells. The regression compares loose and MIX projection directly. The static terrain stores eight bytes per allocated chunk slot. M9-3 removes permanent bridge overlay blockers from the underlying terrain. M9-3 recorded `c271b0d83be996da` and a largest component of 8,842 cells. M10.5 exposes beach edges to units with beach access. The raw projection now has fingerprint `c7eedf7438606675`. The largest ground-only component remains 8,842 cells. Separate spans and links describe crossings in compiled maps. Terrain objects block their anchor cells. This map test measures the static graph. The entity movement workload is verified separately.
