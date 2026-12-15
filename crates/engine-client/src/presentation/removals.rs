// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A committed removal carries its originating ability independently of artwork.
//! Each consumer may opt out of its usual destruction response.

use engine_render_proto::fx::CueKind;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RemovalFilter(Vec<u32>);

impl RemovalFilter {
    #[cfg(feature = "app")]
    pub(crate) fn from_ids(mut ids: Vec<u32>) -> Option<Self> {
        ids.sort_unstable();
        (!ids.windows(2).any(|pair| pair[0] == pair[1])).then_some(Self(ids))
    }

    pub(crate) fn accepts(&self, kind: &CueKind) -> bool {
        !matches!(kind, CueKind::EntityDestroyed { ability: Some(id), .. }
            if self.0.binary_search(id).is_ok())
    }
}
