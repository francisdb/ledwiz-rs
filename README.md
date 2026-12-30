# ledwiz

Finds [LED-Wiz](https://groovygamegear.com/) boards over USB HID and drives their 32 outputs, on Linux, Windows and macOS.

```rust,no_run
use std::time::Duration;
use ledwiz::Level;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut devices = ledwiz::find()?.into_iter();
    let device = devices.find(|d| !d.is_pinscape()).ok_or("no LED-Wiz found")?;
    println!("{device} at {}", device.path);

    let mut board = device.open()?;
    board.set(1, Level::FULL)?;
    board.set(2, Level::dimmed(24))?; // from 1 to 48
    std::thread::sleep(Duration::from_millis(500));
    board.all_off()?;
    Ok(())
}
```

- `find` also lists a Pinscape controller that presents itself as an LED-Wiz. `Device` has the name, maker and USB IDs, and `is_pinscape` to leave it out.
- On Linux, `Device::open` refuses a board that another program of the same user has open. Other systems can't tell.
- `LedWiz::new` takes any `Transport`, for tests without a board.
- The board can repeat a pattern by itself, for lights: `Level::BLINK`, `SAWTOOTH`, `SAW_DOWN` and `SAW_UP`. `set_speed` sets how fast, for all outputs together.

`cargo run --example list` lists the boards and sends them nothing. `cargo run --example patterns 5` shows the patterns on output 5: only for a light.

## Safety

An LED-Wiz has no time limit of its own: a solenoid that stays on gets hot and burns out. `LedWiz` switches everything off when it is opened and when it is dropped. To leave lights on after your program, call `off_on_drop(false)`. Nothing is switched off when the program is killed or hangs, so catch Ctrl+C if yours has outputs on for long.

## Linux

Access to the board takes a udev rule. Put this in `/etc/udev/rules.d/70-ledwiz.rules` and plug the board in again:

```text
# LED-Wiz, any unit number. Also a Pinscape controller that uses an LED-Wiz ID.
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="fafa", ATTRS{idProduct}=="00f?", TAG+="uaccess"

# ZebsBoards output boards, which work like an LED-Wiz.
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="20a0", ATTRS{manufacturer}=="*[Zz]ebs[Bb]oards*", TAG+="uaccess"
```

It is also in [udev/70-ledwiz.rules](https://github.com/francisdb/ledwiz-rs/blob/main/udev/70-ledwiz.rules).

## Thanks

[libdof](https://github.com/vpinball/libdof), the DirectOutput of Visual Pinball on Linux and macOS, showed how to talk to the board: its LED-Wiz driver and its `ledwiz_test` were read before this crate was written. To drive a whole cabinet from a table, with many kinds of boards, use libdof.

## License

MIT, see [LICENSE](https://github.com/francisdb/ledwiz-rs/blob/main/LICENSE).
