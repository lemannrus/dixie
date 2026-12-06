//! Push-to-talk from the Steam Deck back grips, read straight from the controller's
//! hidraw node. hidraw allows multiple readers, so this works alongside Steam and
//! regardless of which window has focus (Steam UI only gets these events when focused).
//!
//! Report layout (same as the Linux hid-steam driver): byte 0..4 = 01 00 09 40,
//! bytes 8..16 = u64 little-endian button mask.

use crate::protocol::UiCommand;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

const DECK_HID_ID: &str = "000028DE:00001205";
const DECK_STATE_HEADER: [u8; 3] = [0x01, 0x00, 0x09];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PttButton {
    L4 = 0,
    R4 = 1,
    L5 = 2,
    R5 = 3,
}

impl PttButton {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "L4" => Some(Self::L4),
            "R4" => Some(Self::R4),
            "L5" => Some(Self::L5),
            "R5" => Some(Self::R5),
            _ => None,
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::R4,
            2 => Self::L5,
            3 => Self::R5,
            _ => Self::L4,
        }
    }

    fn bit(self) -> u32 {
        match self {
            Self::L4 => 41,
            Self::R4 => 42,
            Self::L5 => 15,
            Self::R5 => 16,
        }
    }
}

/// Shared, runtime-changeable PTT button choice.
#[derive(Clone)]
pub struct PttSelection(Arc<AtomicU8>);

impl PttSelection {
    pub fn new(b: PttButton) -> Self {
        Self(Arc::new(AtomicU8::new(b as u8)))
    }
    pub fn set(&self, b: PttButton) {
        self.0.store(b as u8, Ordering::Relaxed);
    }
    pub fn get(&self) -> PttButton {
        PttButton::from_u8(self.0.load(Ordering::Relaxed))
    }
}

/// Pressed state of `button` in a Deck input report, or None for other report types.
pub fn decode(report: &[u8], button: PttButton) -> Option<bool> {
    if report.len() < 16 || report[..3] != DECK_STATE_HEADER {
        return None;
    }
    let mask = u64::from_le_bytes(report[8..16].try_into().ok()?);
    Some(mask & (1u64 << button.bit()) != 0)
}

/// Start watcher threads for every Steam Deck controller hidraw interface found.
/// Only the interface that emits controller-state reports will ever produce events.
pub fn spawn(selection: PttSelection, tx: mpsc::Sender<UiCommand>) {
    let nodes = find_deck_nodes();
    if nodes.is_empty() {
        tracing::debug!("no Steam Deck controller found; hardware PTT disabled");
        return;
    }
    tracing::info!("hardware PTT: watching {}", nodes.join(", "));
    for node in nodes {
        let (selection, tx) = (selection.clone(), tx.clone());
        let _ = std::thread::Builder::new()
            .name(format!("ptt-{node}"))
            .spawn(move || watch(&node, selection, tx));
    }
}

fn find_deck_nodes() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/sys/class/hidraw") else {
        return Vec::new();
    };
    let mut nodes: Vec<String> = entries
        .flatten()
        .filter(|e| {
            std::fs::read_to_string(e.path().join("device/uevent"))
                .map(|u| u.contains(DECK_HID_ID))
                .unwrap_or(false)
        })
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    nodes.sort();
    nodes
}

fn watch(node: &str, selection: PttSelection, tx: mpsc::Sender<UiCommand>) {
    use std::io::Read;
    let path = format!("/dev/{node}");
    loop {
        match std::fs::File::open(&path) {
            Ok(mut f) => {
                let mut buf = [0u8; 64];
                let mut held = false;
                loop {
                    let n = match f.read(&mut buf) {
                        Ok(n) => n,
                        Err(e) => {
                            tracing::debug!("{path}: {e}");
                            break;
                        }
                    };
                    let Some(down) = decode(&buf[..n], selection.get()) else { continue };
                    if down != held {
                        held = down;
                        if tx.blocking_send(UiCommand::Ptt { down }).is_err() {
                            return; // session gone
                        }
                    }
                }
                if held {
                    let _ = tx.blocking_send(UiCommand::Ptt { down: false });
                }
            }
            Err(e) => tracing::debug!("{path}: {e}"),
        }
        // Device vanished (suspend/resume, reconnect): retry.
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(mask: u64) -> [u8; 64] {
        let mut r = [0u8; 64];
        r[..4].copy_from_slice(&[0x01, 0x00, 0x09, 0x40]);
        r[8..16].copy_from_slice(&mask.to_le_bytes());
        r
    }

    #[test]
    fn decodes_back_grips() {
        // Real idle report from a Deck: thumbs resting on the sticks (bits 46, 47).
        let idle = report(0xc0 << 40);
        assert_eq!(decode(&idle, PttButton::L4), Some(false));
        assert_eq!(decode(&report((0xc0 << 40) | (1 << 41)), PttButton::L4), Some(true));
        assert_eq!(decode(&report(1 << 42), PttButton::R4), Some(true));
        assert_eq!(decode(&report(1 << 15), PttButton::L5), Some(true));
        assert_eq!(decode(&report(1 << 16), PttButton::R5), Some(true));
        assert_eq!(decode(&report(1 << 16), PttButton::L4), Some(false));
    }

    #[test]
    fn ignores_other_reports() {
        let mut r = report(1 << 41);
        r[2] = 0x04;
        assert_eq!(decode(&r, PttButton::L4), None);
        assert_eq!(decode(&[0x01, 0x00], PttButton::L4), None);
    }

    #[test]
    fn selection_roundtrip() {
        let s = PttSelection::new(PttButton::L4);
        s.set(PttButton::R5);
        assert_eq!(s.get(), PttButton::R5);
        assert_eq!(PttButton::parse("r4"), Some(PttButton::R4));
        assert_eq!(PttButton::parse("x"), None);
    }
}
