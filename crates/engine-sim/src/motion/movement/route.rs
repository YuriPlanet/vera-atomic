// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A single owned path with an unchanged compact representation for flat maps.
use crate::search::SurfacePathStep;
use engine_map::{CellCoord, SurfaceNode};
use std::collections::VecDeque;

#[derive(Clone)]
pub(super) enum Route {
    Flat(VecDeque<CellCoord>),
    Surface(VecDeque<SurfacePathStep>),
}
impl Default for Route {
    fn default() -> Self {
        Self::Flat(VecDeque::new())
    }
}

pub(super) enum Cells<'a> {
    Flat(std::collections::vec_deque::Iter<'a, CellCoord>),
    Surface(std::collections::vec_deque::Iter<'a, SurfacePathStep>),
}
impl<'a> Iterator for Cells<'a> {
    type Item = &'a CellCoord;
    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Flat(iter) => iter.next(),
            Self::Surface(iter) => iter.next().map(|step| &step.node.cell),
        }
    }
}
pub(super) enum Steps<'a> {
    Flat(std::collections::vec_deque::Iter<'a, CellCoord>),
    Surface(std::collections::vec_deque::Iter<'a, SurfacePathStep>),
}
impl Iterator for Steps<'_> {
    type Item = SurfacePathStep;
    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Flat(iter) => iter.next().copied().map(SurfacePathStep::ground),
            Self::Surface(iter) => iter.next().copied(),
        }
    }
}

impl<'a> IntoIterator for &'a Route {
    type Item = &'a CellCoord;
    type IntoIter = Cells<'a>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl Route {
    pub(super) fn steps(&self) -> Steps<'_> {
        match self {
            Self::Flat(path) => Steps::Flat(path.iter()),
            Self::Surface(path) => Steps::Surface(path.iter()),
        }
    }
    /// Replace the route from an explicit surface rather than inferring it from
    /// an empty or stale path representation.
    pub(super) fn set_single_node(&mut self, node: SurfaceNode) {
        if node.surface.0 == 0 {
            *self = Self::Flat(VecDeque::from([node.cell]));
        } else {
            *self = Self::Surface(VecDeque::from([SurfacePathStep {
                node,
                via_link: false,
            }]));
        }
    }

    pub(super) fn iter(&self) -> Cells<'_> {
        match self {
            Self::Flat(path) => Cells::Flat(path.iter()),
            Self::Surface(path) => Cells::Surface(path.iter()),
        }
    }
    pub(super) fn front(&self) -> Option<&CellCoord> {
        match self {
            Self::Flat(path) => path.front(),
            Self::Surface(path) => path.front().map(|step| &step.node.cell),
        }
    }
    pub(super) fn front_step(&self) -> Option<SurfacePathStep> {
        match self {
            Self::Flat(path) => path.front().copied().map(SurfacePathStep::ground),
            Self::Surface(path) => path.front().copied(),
        }
    }
    pub(super) fn get(&self, index: usize) -> Option<&CellCoord> {
        match self {
            Self::Flat(path) => path.get(index),
            Self::Surface(path) => path.get(index).map(|step| &step.node.cell),
        }
    }
    pub(super) fn clear(&mut self) {
        match self {
            Self::Flat(path) => path.clear(),
            Self::Surface(path) => path.clear(),
        }
    }
    pub(super) fn truncate(&mut self, len: usize) {
        match self {
            Self::Flat(path) => path.truncate(len),
            Self::Surface(path) => path.truncate(len),
        }
    }
    pub(super) fn is_empty(&self) -> bool {
        match self {
            Self::Flat(path) => path.is_empty(),
            Self::Surface(path) => path.is_empty(),
        }
    }
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Flat(path) => path.len(),
            Self::Surface(path) => path.len(),
        }
    }
    pub(super) fn pop_front(&mut self) {
        match self {
            Self::Flat(path) => {
                path.pop_front();
            }
            Self::Surface(path) => {
                path.pop_front();
            }
        }
    }
}
