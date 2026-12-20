// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Default retail archive precedence, in first-match order.

pub(super) const OUTER_ARCHIVES: &[&str] = &["ra2md.mix", "ra2.mix"];
pub(super) const PATCH_ARCHIVES: &[&str] = &["expandmd01.mix"];
pub(super) const ART_ARCHIVES: &[&str] = &[
    "cachemd.mix",
    "cache.mix",
    "conqmd.mix",
    "conquermd.mix",
    "conquer.mix",
    "isogenmd.mix",
    "isogen.mix",
    "genermd.mix",
    "generic.mix",
];
pub(super) const CHILD_ARCHIVES: &[&str] = &[
    "localmd.mix",
    "local.mix",
    "temperat.mix",
    "tem.mix",
    "isotemmd.mix",
    "isotemp.mix",
    "snowmd.mix",
    "snow.mix",
    "sno.mix",
    "isosnomd.mix",
    "isosnow.mix",
    "urban.mix",
    "urb.mix",
    "isourbmd.mix",
    "isourb.mix",
    "lunar.mix",
    "lun.mix",
    "isolunmd.mix",
    "isolun.mix",
    "desert.mix",
    "des.mix",
    "isodesmd.mix",
    "isodes.mix",
    "urbann.mix",
    "ubn.mix",
    "isoubnmd.mix",
    "isoubn.mix",
];
