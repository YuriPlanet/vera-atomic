# Provenance

The read-only Base64, LZO1X and LCW decoders in `src/base64.rs`, `src/lzo.rs`, and `src/lcw.rs` are modified from VERA20K, commit `2b49b6823e1c627791533f2c183bc63c14ee5458`, copyright its upstream authors, including Halvor Nikolai Rusten. They are distributed under GPL version 3 with the upstream section 7 provenance and trademark terms. The upstream license and legal terms are preserved in `../engine-assets/LICENSE-GPL` and `../engine-assets/LEGAL.md`. This is an unofficial extraction, not an official VERA20K build. Encoding routines were omitted. The ramp corner-height table in `src/retail.rs` is also adapted from `src/map/corner_heights.rs` at the same commit. No game data is included.

## Local Anytown verification

Set `VERA_RETAIL_ASSET_DIR` to a local game directory and run the retail map regression.

```powershell
cargo test --locked -p engine-client --no-default-features --features app --bin vera-headless retail_anytown_raw_records -- --ignored --nocapture
```

`multimd.mix/XMP03T4.MAP` produced 10,286 playable cells, 8,841 GroundTrack-passable cells and 8,809 cells in its largest connected component. The earlier map encoding produced fingerprint `9ac8cea222741b15`. Commit `3b07453f2a41f930d6afff0ec6942c0a7abb2e1a` added land type to the fingerprint; the later baseline for the local installed map is `742af7f722e21092`. The regression also compares loose and MIX projection directly. The static terrain stores eight bytes per allocated chunk slot. The M1 projection blocks bridge and tunnel crossings and unknown slopes. Terrain objects block their anchor cells. This map test measures the static graph. The entity movement workload is verified separately.
