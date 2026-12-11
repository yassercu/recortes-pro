//! Short-lived capture registry (SPEC §4–§6).
//!
//! The editor, the pinned image and the OCR command all need the original pixels of a
//! finished capture. Reaching for another screen grab would be wrong (the desktop may have
//! changed), so every delivered capture is kept here under a numeric id, evicting the
//! oldest one past [`CAPACITY`].

use std::collections::VecDeque;
use std::sync::Mutex;

use image::RgbaImage;

use crate::capture::geometry::Rect;

/// How many captures stay available for the editor, pins and OCR.
pub const CAPACITY: usize = 10;

#[derive(Debug, thiserror::Error)]
pub enum HandoffError {
    #[error("la captura {0} ya no está disponible")]
    Missing(u64),
    #[error("el registro de capturas está bloqueado")]
    Poisoned,
}

/// A capture plus everything the windows need to place themselves.
#[derive(Debug, Clone)]
pub struct Capture {
    pub id: u64,
    pub image: RgbaImage,
    /// Absolute physical rect the capture came from; `None` for stitched captures.
    pub origin: Option<Rect>,
}

impl Capture {
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (self.image.width(), self.image.height())
    }
}

#[derive(Debug)]
struct Inner {
    next_id: u64,
    entries: VecDeque<Capture>,
}

impl Default for Inner {
    fn default() -> Self {
        Self { next_id: 1, entries: VecDeque::with_capacity(CAPACITY) }
    }
}

/// Managed state holding the last captures by id (least-recently-used first).
#[derive(Default)]
pub struct HandoffState(Mutex<Inner>);

impl HandoffState {
    /// Registers a capture and returns its id, evicting the oldest one when full.
    pub fn insert(&self, image: RgbaImage, origin: Option<Rect>) -> Result<u64, HandoffError> {
        let mut guard = self.0.lock().map_err(|_| HandoffError::Poisoned)?;
        let id = guard.next_id;
        guard.next_id = guard.next_id.saturating_add(1);
        guard.entries.push_back(Capture { id, image, origin });
        while guard.entries.len() > CAPACITY {
            guard.entries.pop_front();
        }
        Ok(id)
    }

    /// Returns a copy of the capture and marks it as recently used.
    pub fn get(&self, id: u64) -> Result<Capture, HandoffError> {
        let mut guard = self.0.lock().map_err(|_| HandoffError::Poisoned)?;
        let position = guard
            .entries
            .iter()
            .position(|capture| capture.id == id)
            .ok_or(HandoffError::Missing(id))?;
        let capture = guard.entries.remove(position).ok_or(HandoffError::Missing(id))?;
        let clone = capture.clone();
        guard.entries.push_back(capture);
        Ok(clone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn image(value: u8) -> RgbaImage {
        RgbaImage::from_pixel(2, 2, Rgba([value, value, value, 255]))
    }

    #[test]
    fn ids_start_at_one_and_increase() {
        let state = HandoffState::default();
        assert_eq!(state.insert(image(1), None).expect("primera"), 1);
        assert_eq!(state.insert(image(2), None).expect("segunda"), 2);
    }

    #[test]
    fn get_returns_the_stored_pixels_and_origin() {
        let state = HandoffState::default();
        let origin = Rect::new(10, 20, 30, 40);
        let id = state.insert(image(7), Some(origin)).expect("alta");
        let capture = state.get(id).expect("lectura");
        assert_eq!(capture.id, id);
        assert_eq!(capture.origin, Some(origin));
        assert_eq!(capture.image.get_pixel(0, 0), &Rgba([7, 7, 7, 255]));
    }

    #[test]
    fn missing_ids_are_reported() {
        let state = HandoffState::default();
        assert!(matches!(state.get(99), Err(HandoffError::Missing(99))));
        let id = state.insert(image(1), None).expect("alta");
        assert_eq!(state.get(id).expect("lectura").id, id);
    }

    #[test]
    fn capacity_evicts_the_oldest_capture() {
        let state = HandoffState::default();
        let mut last = 0;
        for value in 0..(CAPACITY as u8 + 3) {
            last = state.insert(image(value), None).expect("alta");
        }
        assert!(matches!(state.get(1), Err(HandoffError::Missing(1))));
        assert!(state.get(last).is_ok());
        assert_eq!(last, CAPACITY as u64 + 3);
    }

    #[test]
    fn reading_refreshes_the_lru_position() {
        let state = HandoffState::default();
        let first = state.insert(image(1), None).expect("primera");
        for value in 0..(CAPACITY as u8 - 1) {
            state.insert(image(value), None).expect("alta");
        }
        state.get(first).expect("refresco");
        // One more insert must evict the second capture, not the refreshed first one.
        state.insert(image(9), None).expect("extra");
        assert!(state.get(first).is_ok());
        assert!(matches!(state.get(2), Err(HandoffError::Missing(2))));
    }
}
