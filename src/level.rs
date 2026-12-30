/// How bright, or how strong, an output is, or a pattern that the board
/// repeats by itself.
///
/// The patterns are for lights: a solenoid or relay would keep switching.
/// [`LedWiz::set_speed`](crate::LedWiz::set_speed) sets how fast they go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Level(u8);

impl Level {
    /// Off.
    pub const OFF: Self = Self(0);
    /// Fully on, without PWM. The one to use for solenoids and motors.
    pub const FULL: Self = Self(49);
    /// Gradually up, gradually down.
    pub const SAWTOOTH: Self = Self(129);
    /// On and off.
    pub const BLINK: Self = Self(130);
    /// Fully on at once, gradually down.
    pub const SAW_DOWN: Self = Self(131);
    /// Gradually up to fully on, off at once.
    pub const SAW_UP: Self = Self(132);

    /// Dimmed with PWM, from 1 to 48. 0 is off, and more than 48 counts as
    /// 48.
    pub const fn dimmed(brightness: u8) -> Self {
        Self(if brightness > 48 { 48 } else { brightness })
    }

    /// From a level of 0 to 255, as DOF and DMX have them. 255 is
    /// [`FULL`](Self::FULL), and only 0 is off.
    pub const fn from_byte(level: u8) -> Self {
        match level {
            0 => Self::OFF,
            255 => Self::FULL,
            _ => {
                let part = (level as u16 * 48 / 255) as u8;
                Self(if part == 0 { 1 } else { part })
            }
        }
    }

    /// Whether it is more than off.
    pub const fn is_on(self) -> bool {
        self.0 > 0
    }

    /// As the board takes it.
    pub(crate) const fn value(self) -> u8 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_stay_within_what_the_board_takes() {
        assert_eq!(Level::dimmed(0), Level::OFF);
        assert_eq!(Level::dimmed(24).value(), 24);
        assert_eq!(Level::dimmed(200).value(), 48);
        assert_eq!(Level::from_byte(0), Level::OFF);
        assert_eq!(Level::from_byte(1).value(), 1);
        assert_eq!(Level::from_byte(128).value(), 24);
        assert_eq!(Level::from_byte(254).value(), 47);
        assert_eq!(Level::from_byte(255), Level::FULL);
    }
}
