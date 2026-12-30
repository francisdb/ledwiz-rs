//! The LED-Wiz protocol: 8-byte packets, without answers.

use std::io;
use std::time::{Duration, Instant};

use crate::{Error, Level, OUTPUTS, Result, Usb};

/// What an LED-Wiz is told in one go.
pub type Packet = [u8; 8];

/// The time between two packets. An LED-Wiz is a low-speed USB device, and
/// this is the shortest interval USB has for those.
const GAP: Duration = Duration::from_millis(10);

/// How often a packet is offered before it counts as failed.
const TRIES: usize = 3;

/// What takes the packets: a board, or something that stands in for one in
/// a test.
pub trait Transport {
    /// Sends one packet.
    fn write(&mut self, packet: &Packet) -> io::Result<()>;
}

impl<T: Transport + ?Sized> Transport for &mut T {
    fn write(&mut self, packet: &Packet) -> io::Result<()> {
        (**self).write(packet)
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn write(&mut self, packet: &Packet) -> io::Result<()> {
        (**self).write(packet)
    }
}

/// Which outputs are on, and the speed of the patterns.
fn switches(levels: &[Level; OUTPUTS], speed: u8) -> Packet {
    let mut bits = [0u8; 4];
    for (byte, eight) in bits.iter_mut().zip(levels.chunks(8)) {
        for (bit, level) in eight.iter().enumerate() {
            *byte |= u8::from(level.is_on()) << bit;
        }
    }
    let [a, b, c, d] = bits;
    [0x40, a, b, c, d, speed, 0, 0]
}

/// A board that is open.
///
/// Everything is switched off when it is opened, as the board can't tell
/// what is on, and again when it is dropped with something on, unless
/// [`off_on_drop`](Self::off_on_drop) says otherwise. A program that is
/// killed drops nothing.
pub struct LedWiz<T: Transport = Usb> {
    transport: T,
    levels: [Level; OUTPUTS],
    /// As the board has it; not known at first and after a failure.
    brightness: Option<[u8; OUTPUTS]>,
    /// Unless the last thing it was told is to switch everything off.
    may_be_on: bool,
    off_on_drop: bool,
    speed: u8,
    last: Option<Instant>,
}

impl<T: Transport> LedWiz<T> {
    /// Drives what is at the other end of `transport`, and starts by
    /// switching everything off. For a real board, see
    /// [`Device::open`](crate::Device::open).
    pub fn new(transport: T) -> Result<Self> {
        let mut board = Self {
            transport,
            levels: [Level::OFF; OUTPUTS],
            brightness: None,
            may_be_on: false,
            off_on_drop: true,
            speed: 2,
            last: None,
        };
        board.all_off()?;
        Ok(board)
    }

    /// Whether dropping it switches everything off, which it does unless
    /// this is called with `false`. The board then keeps its outputs as they
    /// are, patterns included, for as long as it has power: for lights, not
    /// for solenoids.
    pub fn off_on_drop(&mut self, off: bool) {
        self.off_on_drop = off;
    }

    /// The levels that were set last, output 1 first.
    pub fn levels(&self) -> &[Level; OUTPUTS] {
        &self.levels
    }

    /// Sets every output, output 1 first.
    ///
    /// Takes some 10 ms, and 50 ms when a brightness changes: packets go out
    /// 10 ms apart.
    pub fn set_all(&mut self, levels: &[Level; OUTPUTS]) -> Result<()> {
        self.levels = *levels;
        if levels.iter().any(|l| l.is_on()) {
            self.may_be_on = true;
            self.set_brightness()?;
        }
        self.send(&switches(levels, self.speed))
    }

    /// How fast the patterns of [`Level`] go, for all outputs together: from
    /// 1, some 4 times a second, to 7, once in some 1.75 seconds. It starts
    /// at 2; what is below 1 or above 7 counts as 1 or 7.
    pub fn set_speed(&mut self, speed: u8) -> Result<()> {
        self.speed = speed.clamp(1, 7);
        self.send(&switches(&self.levels, self.speed))
    }

    /// Sets one output, from 1 to 32, and leaves the others as they are.
    pub fn set(&mut self, output: usize, level: Level) -> Result<()> {
        let mut levels = self.levels;
        let slot = output
            .checked_sub(1)
            .and_then(|index| levels.get_mut(index))
            .ok_or(Error::NoSuchOutput(output))?;
        *slot = level;
        self.set_all(&levels)
    }

    /// Switches everything off, and keeps trying for a second or so when
    /// that fails.
    pub fn all_off(&mut self) -> Result<()> {
        self.levels = [Level::OFF; OUTPUTS];
        let off = switches(&self.levels, self.speed);
        // Twice: there is no answer that says the first one arrived.
        let mut result = self.send(&off).and_then(|()| self.send(&off));
        for _ in 0..20 {
            if result.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
            result = self.send(&off);
        }
        if result.is_ok() {
            self.may_be_on = false;
        }
        result
    }

    fn set_brightness(&mut self) -> Result<()> {
        // An output that is off keeps the brightness it had: this comes
        // before the switches, so it may still be on.
        let known = self.brightness.unwrap_or([Level::FULL.value(); OUTPUTS]);
        let mut wanted = known;
        for (value, level) in wanted.iter_mut().zip(&self.levels) {
            if level.is_on() {
                *value = level.value();
            }
        }
        if self.brightness == Some(wanted) {
            return Ok(());
        }
        // Also starts the four packets at the first eight outputs.
        if self.brightness.is_none() {
            self.send(&switches(&[Level::OFF; OUTPUTS], self.speed))?;
        }
        self.brightness = None;
        for eight in wanted.chunks(8) {
            let mut packet = Packet::default();
            packet.iter_mut().zip(eight).for_each(|(p, b)| *p = *b);
            self.send(&packet)?;
        }
        self.brightness = Some(wanted);
        Ok(())
    }

    /// Sends one packet, no sooner than [`GAP`] after the one before. That
    /// also goes for another try.
    fn send(&mut self, packet: &Packet) -> Result<()> {
        let mut tries = 0;
        loop {
            if let Some(last) = self.last {
                std::thread::sleep(GAP.saturating_sub(last.elapsed()));
            }
            let result = self.transport.write(packet);
            self.last = Some(Instant::now());
            tries += 1;
            match result {
                Err(_) if tries < TRIES => {}
                result => return result.map_err(Error::Send),
            }
        }
    }
}

impl<T: Transport> Drop for LedWiz<T> {
    fn drop(&mut self) {
        if self.off_on_drop && self.may_be_on {
            if let Err(e) = self.all_off() {
                log::error!("the LED-Wiz is closed with outputs that may still be on: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFF: Packet = [0x40, 0, 0, 0, 0, 2, 0, 0];

    #[derive(Default)]
    struct Paper {
        packets: Vec<Packet>,
        /// How many writes from now fail.
        failing: usize,
    }

    impl Transport for Paper {
        fn write(&mut self, packet: &Packet) -> io::Result<()> {
            if self.failing > 0 {
                self.failing -= 1;
                return Err(io::Error::other("unplugged"));
            }
            self.packets.push(*packet);
            Ok(())
        }
    }

    /// What was sent since the last time.
    fn sent(board: &mut LedWiz<Paper>) -> Vec<Packet> {
        std::mem::take(&mut board.transport.packets)
    }

    #[test]
    fn a_pulse_changes_one_bit_and_is_not_dimmed() {
        let mut board = LedWiz::new(Paper::default()).unwrap();
        assert_eq!(sent(&mut board), [OFF, OFF]);
        board.set(21, Level::FULL).unwrap();
        let mut expected = vec![OFF];
        expected.extend([[49; 8]; 4]);
        expected.push([0x40, 0, 0, 0b1_0000, 0, 2, 0, 0]);
        assert_eq!(sent(&mut board), expected);
        board.all_off().unwrap();
        assert_eq!(sent(&mut board), [OFF, OFF]);
        // The brightness is known by now: one packet is enough.
        board.set(32, Level::FULL).unwrap();
        assert_eq!(sent(&mut board), [[0x40, 0, 0, 0, 0x80, 2, 0, 0]]);
    }

    #[test]
    fn a_dimmed_output_gets_its_own_brightness() {
        let mut board = LedWiz::new(Paper::default()).unwrap();
        board.set(18, Level::dimmed(24)).unwrap();
        let packets = sent(&mut board);
        assert_eq!(packets[5], [49, 24, 49, 49, 49, 49, 49, 49]);
        assert_eq!(packets[7], [0x40, 0, 0, 0b10, 0, 2, 0, 0]);
    }

    #[test]
    fn the_board_repeats_a_pattern_at_the_speed_set() {
        let mut board = LedWiz::new(Paper::default()).unwrap();
        sent(&mut board);
        board.set_speed(4).unwrap();
        assert_eq!(sent(&mut board), [[0x40, 0, 0, 0, 0, 4, 0, 0]]);
        let patterns = [
            Level::SAWTOOTH,
            Level::BLINK,
            Level::SAW_DOWN,
            Level::SAW_UP,
        ];
        let mut levels = [Level::OFF; OUTPUTS];
        levels[..4].copy_from_slice(&patterns);
        board.set_all(&levels).unwrap();
        let packets = sent(&mut board);
        assert_eq!(packets[1], [129, 130, 131, 132, 49, 49, 49, 49]);
        assert_eq!(packets[5], [0x40, 0b1111, 0, 0, 0, 4, 0, 0]);
        board.set_speed(200).unwrap();
        assert_eq!(sent(&mut board), [[0x40, 0b1111, 0, 0, 0, 7, 0, 0]]);
    }

    #[test]
    fn a_dimmed_output_does_not_flash_when_only_it_goes_off() {
        let mut board = LedWiz::new(Paper::default()).unwrap();
        board.set(1, Level::dimmed(5)).unwrap();
        board.set(2, Level::FULL).unwrap();
        sent(&mut board);
        board.set(1, Level::OFF).unwrap();
        assert_eq!(sent(&mut board), [[0x40, 0b10, 0, 0, 0, 2, 0, 0]]);
    }

    #[test]
    fn there_are_32_outputs() {
        let mut board = LedWiz::new(Paper::default()).unwrap();
        sent(&mut board);
        for output in [0, 33] {
            let result = board.set(output, Level::FULL);
            assert!(matches!(result, Err(Error::NoSuchOutput(o)) if o == output));
        }
        assert!(sent(&mut board).is_empty());
    }

    #[test]
    fn dropping_switches_off_what_is_on() {
        let mut paper = Paper::default();
        LedWiz::new(&mut paper)
            .unwrap()
            .set(1, Level::FULL)
            .unwrap();
        assert!(
            paper
                .packets
                .ends_with(&[[0x40, 1, 0, 0, 0, 2, 0, 0], OFF, OFF])
        );
        paper.packets.clear();
        drop(LedWiz::new(&mut paper).unwrap());
        assert_eq!(paper.packets, [OFF, OFF]);
    }

    #[test]
    fn lights_can_stay_on_after_dropping() {
        let mut paper = Paper::default();
        let mut board = LedWiz::new(&mut paper).unwrap();
        board.off_on_drop(false);
        board.set(1, Level::FULL).unwrap();
        drop(board);
        assert!(paper.packets.ends_with(&[[0x40, 1, 0, 0, 0, 2, 0, 0]]));
    }

    #[test]
    fn switching_off_does_not_give_up_at_once() {
        let mut board = LedWiz::new(Paper::default()).unwrap();
        board.set(1, Level::FULL).unwrap();
        sent(&mut board);
        board.transport.failing = 12;
        board.all_off().unwrap();
        assert_eq!(sent(&mut board), [OFF]);
    }

    #[test]
    fn a_packet_that_fails_is_sent_again_after_a_pause() {
        let mut board = LedWiz::new(Paper::default()).unwrap();
        board.set(1, Level::FULL).unwrap();
        sent(&mut board);
        board.transport.failing = TRIES - 1;
        let start = Instant::now();
        board.set(1, Level::OFF).unwrap();
        assert!(start.elapsed() >= GAP * 2);
        assert_eq!(sent(&mut board), [OFF]);
    }

    #[test]
    fn after_a_failure_the_brightness_is_sent_again() {
        let mut board = LedWiz::new(Paper::default()).unwrap();
        board.set(1, Level::FULL).unwrap();
        board.transport.failing = TRIES;
        assert!(matches!(
            board.set(1, Level::dimmed(3)),
            Err(Error::Send(_))
        ));
        sent(&mut board);
        board.set(1, Level::dimmed(3)).unwrap();
        let packets = sent(&mut board);
        assert_eq!(packets.len(), 6);
        assert_eq!(packets[1], [3, 49, 49, 49, 49, 49, 49, 49]);
    }
}
