//! The volume watcher: compares the volume list with the last one and sends `VolumeEvent`s.

use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use crate::{Platform, VolumeEvent, VolumeInfo};

/// The volumes seen last; `update` tells what changed since.
#[derive(Clone, Debug, Default)]
pub struct VolumeList {
    volumes: Vec<VolumeInfo>,
}

impl VolumeList {
    pub fn volumes(&self) -> &[VolumeInfo] {
        &self.volumes
    }

    /// Replaces the list and gives the changes: removals first, so that a new volume at the mount
    /// point of a removed one is reported after its removal; then additions and changes in list order.
    pub fn update(&mut self, volumes: Vec<VolumeInfo>) -> Vec<VolumeEvent> {
        let mut events: Vec<VolumeEvent> = self
            .volumes
            .iter()
            .filter(|old| !volumes.iter().any(|new| new.is_same_volume(old)))
            .map(|old| VolumeEvent::Removed(old.mount.clone()))
            .collect();
        for new in &volumes {
            match self.volumes.iter().find(|old| old.is_same_volume(new)) {
                Some(old) if old == new => {}
                Some(_) => events.push(VolumeEvent::Changed(new.clone())),
                None => events.push(VolumeEvent::Added(new.clone())),
            }
        }
        self.volumes = volumes;
        events
    }
}

/// Polls the volumes of a platform on its own thread and sends each change. The first poll sends
/// every mounted volume as added. Dropping the watcher ends the thread.
pub struct VolumeWatcher {
    // Dropping the sender wakes the thread, which then ends.
    _stop: mpsc::Sender<()>,
}

impl VolumeWatcher {
    /// How often the volumes are read (`architecture.md` 4.2).
    pub const INTERVAL: Duration = Duration::from_millis(1500);

    pub fn start(
        platform: Arc<dyn Platform>,
        interval: Duration,
        mut send: impl FnMut(VolumeEvent) + Send + 'static,
    ) -> VolumeWatcher {
        let (stop, stopped) = mpsc::channel::<()>();
        thread::Builder::new()
            .name("volumes".into())
            .spawn(move || {
                let mut list = VolumeList::default();
                loop {
                    // On a kiosk new sticks are mounted here, so that they are listed in the same round.
                    if let Err(error) = platform.mount_new_volumes() {
                        log::warn!("cannot mount new volumes: {error}");
                    }
                    list.update(platform.volumes())
                        .into_iter()
                        .for_each(&mut send);
                    if stopped.recv_timeout(interval) != Err(RecvTimeoutError::Timeout) {
                        break;
                    }
                }
            })
            .expect("the volume watcher thread starts");
        VolumeWatcher { _stop: stop }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::FakePlatform;

    fn stick(mount: &str, label: &str) -> VolumeInfo {
        FakePlatform::stick(Path::new(mount), label)
    }

    #[test]
    fn first_list_adds_every_volume() {
        let mut list = VolumeList::default();
        let (a, b) = (stick("/media/a", "A"), stick("/media/b", "B"));
        let events = list.update(vec![a.clone(), b.clone()]);
        assert_eq!(events, vec![VolumeEvent::Added(a), VolumeEvent::Added(b)]);
        assert_eq!(list.volumes().len(), 2);
    }

    #[test]
    fn scripted_lists_give_added_removed_and_changed() {
        let a = stick("/media/a", "A");
        let b = stick("/media/b", "B");
        let fuller_a = VolumeInfo {
            free: a.free - 4096,
            ..a.clone()
        };
        let read_only_b = VolumeInfo {
            read_only: true,
            ..b.clone()
        };
        let script: Vec<(Vec<VolumeInfo>, Vec<VolumeEvent>)> = vec![
            (vec![a.clone()], vec![VolumeEvent::Added(a.clone())]),
            (vec![a.clone()], vec![]),
            (
                vec![a.clone(), b.clone()],
                vec![VolumeEvent::Added(b.clone())],
            ),
            (
                vec![fuller_a.clone(), b.clone()],
                vec![VolumeEvent::Changed(fuller_a.clone())],
            ),
            (vec![b.clone(), fuller_a.clone()], vec![]),
            (
                vec![read_only_b.clone()],
                vec![
                    VolumeEvent::Removed(PathBuf::from("/media/a")),
                    VolumeEvent::Changed(read_only_b.clone()),
                ],
            ),
            (
                vec![],
                vec![VolumeEvent::Removed(PathBuf::from("/media/b"))],
            ),
        ];
        let mut list = VolumeList::default();
        for (step, (volumes, expected)) in script.into_iter().enumerate() {
            assert_eq!(list.update(volumes), expected, "step {step}");
        }
    }

    #[test]
    fn other_stick_at_the_same_mount_point_is_removed_then_added() {
        let mut list = VolumeList::default();
        list.update(vec![stick("/media/USB", "ONE")]);
        let other = stick("/media/USB", "TWO");
        let events = list.update(vec![other.clone()]);
        assert_eq!(
            events,
            vec![
                VolumeEvent::Removed(PathBuf::from("/media/USB")),
                VolumeEvent::Added(other)
            ]
        );
    }

    #[test]
    fn watcher_thread_sends_changes_and_ends_when_dropped() {
        let platform = Arc::new(FakePlatform::new(Path::new("/home/test")));
        let a = stick("/media/a", "A");
        platform.set_volumes(vec![a.clone()]);
        let (sender, events) = mpsc::channel();
        let watcher =
            VolumeWatcher::start(platform.clone(), Duration::from_millis(5), move |event| {
                let _ = sender.send(event);
            });
        let wait = Duration::from_secs(5);
        assert_eq!(events.recv_timeout(wait), Ok(VolumeEvent::Added(a)));

        let b = stick("/media/b", "B");
        platform.set_volumes(vec![b.clone()]);
        assert_eq!(
            events.recv_timeout(wait),
            Ok(VolumeEvent::Removed(PathBuf::from("/media/a")))
        );
        assert_eq!(events.recv_timeout(wait), Ok(VolumeEvent::Added(b)));

        drop(watcher);
        // The thread ends and drops the closure with its sender.
        assert_eq!(
            events.recv_timeout(wait),
            Err(RecvTimeoutError::Disconnected)
        );
    }
}
