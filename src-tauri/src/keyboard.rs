use rdev::{listen, Event, EventType, Key};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Instant;
use tokio::sync::mpsc;

struct SpaceTracker {
    count: u32,
    last_press: Option<Instant>,
}

impl SpaceTracker {
    fn new() -> Self {
        Self {
            count: 0,
            last_press: None,
        }
    }

    /// Returns true when 3 consecutive spaces are detected within the time window.
    fn on_key_press(&mut self, key: Key) -> bool {
        if key == Key::Space {
            let now = Instant::now();
            if let Some(last) = self.last_press {
                if now.duration_since(last).as_millis() > 600 {
                    self.count = 1;
                } else {
                    self.count += 1;
                }
            } else {
                self.count = 1;
            }
            self.last_press = Some(now);

            if self.count >= 3 {
                self.count = 0;
                self.last_press = None;
                return true;
            }
        } else {
            // Any non-space key resets the counter
            self.count = 0;
            self.last_press = None;
        }
        false
    }
}

pub fn start_listener(tx: mpsc::UnboundedSender<()>, enabled: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut tracker = SpaceTracker::new();

        if let Err(e) = listen(move |event: Event| {
            if !enabled.load(Ordering::Relaxed) {
                return;
            }
            if let EventType::KeyPress(key) = event.event_type {
                if tracker.on_key_press(key) {
                    let _ = tx.send(());
                }
            }
        }) {
            log::error!("Failed to listen for keyboard events: {:?}", e);
        }
    });
}
