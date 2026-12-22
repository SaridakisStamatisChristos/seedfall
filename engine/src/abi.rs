//! The narrow C interface the web page calls. This is the only `unsafe` code.
//!
//! Protocol: write a UTF-8 link into memory from [`sf_alloc`], call
//! [`sf_create`], then [`sf_step`] until it returns 0. Afterwards fetch each
//! block with [`sf_block`] and [`sf_len`]. Errors arrive as block 0.

use crate::link::YEARS;
use crate::{Genesis, World};

/// A world plus the byte blocks prepared for JavaScript.
#[derive(Default)]
pub struct Session {
    world: Option<World>,
    failed: bool,
    blocks: Vec<Vec<u8>>,
}

fn le16(it: impl Iterator<Item = u16>) -> Vec<u8> {
    it.flat_map(u16::to_le_bytes).collect()
}
fn le32(it: impl Iterator<Item = u32>) -> Vec<u8> {
    it.flat_map(u32::to_le_bytes).collect()
}

impl Session {
    pub fn open(link: &str) -> Self {
        match Genesis::parse(link) {
            Ok(g) => Self { world: Some(World::new(g)), ..Self::default() },
            Err(e) => Self { failed: true, blocks: vec![e.into_bytes()], ..Self::default() },
        }
    }

    /// Advance; returns the years still to come. Prepares blocks at the end.
    pub fn step(&mut self, years: i32) -> i32 {
        let Some(w) = &mut self.world else { return 0 };
        for _ in 0..years {
            w.step();
        }
        if w.year >= YEARS && self.blocks.is_empty() {
            self.blocks = vec![
                w.to_json().into_bytes(),
                le16(w.land.elev.iter().map(|&e| e as u16)),
                w.land.biome.clone(),
                w.land.river.clone(),
                le16(w.land.down.iter().copied()),
                le32(w.year_at.iter().copied()),
                le16(w.delta.iter().flatten().copied()),
                le32(w.town_series().into_iter()),
                le32(w.realm_series().into_iter()),
                le32(w.world_pop.iter().copied()),
                w.hashes.iter().flat_map(|h| h.to_le_bytes()).collect(),
            ];
        }
        YEARS - w.year
    }

    pub fn block(&self, i: usize) -> &[u8] {
        self.blocks.get(i).map_or(&[], Vec::as_slice)
    }
}

#[no_mangle]
pub extern "C" fn sf_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// # Safety
/// `ptr` and `len` must come from one [`sf_alloc`] call; it is freed here.
#[no_mangle]
pub unsafe extern "C" fn sf_create(ptr: *mut u8, len: usize) -> *mut Session {
    let bytes = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) };
    Box::into_raw(Box::new(Session::open(&String::from_utf8_lossy(&bytes))))
}

/// # Safety
/// `s` must be a live pointer from [`sf_create`].
#[no_mangle]
pub unsafe extern "C" fn sf_failed(s: *const Session) -> i32 {
    i32::from(unsafe { &*s }.failed)
}

/// # Safety
/// `s` must be a live pointer from [`sf_create`].
#[no_mangle]
pub unsafe extern "C" fn sf_step(s: *mut Session, years: i32) -> i32 {
    unsafe { &mut *s }.step(years)
}

/// # Safety
/// `s` must be a live pointer from [`sf_create`].
#[no_mangle]
pub unsafe extern "C" fn sf_block(s: *const Session, i: usize) -> *const u8 {
    unsafe { &*s }.block(i).as_ptr()
}

/// # Safety
/// `s` must be a live pointer from [`sf_create`].
#[no_mangle]
pub unsafe extern "C" fn sf_len(s: *const Session, i: usize) -> usize {
    unsafe { &*s }.block(i).len()
}
