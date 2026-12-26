//! Measured output changes and key-only feedback on fixed-volume devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Up,
    Down,
    Muted,
    Unmuted,
    ToggleMute,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volume {
    pub change: Change,
    /// Only a measured level. A key press alone gives no information about this.
    pub level: Option<f32>,
}

impl Volume {
    pub const fn key(change: Change) -> Self {
        Self { change, level: None }
    }

    pub fn loud(self) -> bool {
        matches!(self.change, Change::Up | Change::Unmuted)
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Output {
    pub level: Option<f32>,
    pub muted: Option<bool>,
}

impl Output {
    pub fn changed_from(self, previous: Self) -> Option<Volume> {
        let change = match (previous.muted, self.muted) {
            (Some(false), Some(true)) => Change::Muted,
            (Some(true), Some(false)) => Change::Unmuted,
            _ => {
                let delta = self.level? - previous.level?;
                if delta.abs() < 0.0001 {
                    return None;
                }
                if delta > 0.0 { Change::Up } else { Change::Down }
            }
        };
        Some(Volume { change, level: self.level })
    }
}

#[test]
fn disappearing_properties_do_not_mean_mute() {
    let low = Output { level: Some(0.25), muted: Some(false) };
    let high = Output { level: Some(0.8), ..low };
    let muted = Output { muted: Some(true), ..low };
    assert_eq!(high.changed_from(low).unwrap().change, Change::Up);
    assert_eq!(low.changed_from(high).unwrap().change, Change::Down);
    assert_eq!(muted.changed_from(high).unwrap().change, Change::Muted);
    assert_eq!(low.changed_from(muted).unwrap().change, Change::Unmuted);
    assert_eq!(Output::default().changed_from(high), None);
    assert_eq!(high.changed_from(Output::default()), None);
}
