# ledwiz

Finds [LED-Wiz](https://groovygamegear.com/) boards over USB HID and drives their 32 outputs, on Linux, Windows and macOS.

```rust,no_run
use std::time::Duration;
use ledwiz::Level;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let device = ledwiz::find()?.into_iter().next().ok_or("no LED-Wiz found")?;
    println!("{device} at {}", device.path);

    let mut board = device.open()?;
    board.set(1, Level::FULL)?;
    board.set(2, Level::dimmed(24))?; // from 1 to 48
    std::thread::sleep(Duration::from_millis(500));
    board.all_off()?;
    Ok(())
}
```

- `find` leaves out a Pinscape controller that presents itself with the IDs of an LED-Wiz, and opening one by its path is refused.
- On Linux, `Device::open` refuses a board that another program of the same user has open. Other systems can't tell.
- `LedWiz::new` takes any `Transport`, for tests without a board.
- The blink patterns of the board itself are not supported.

`cargo run --example list` lists the boards and sends them nothing.

## Safety

An LED-Wiz has no time limit of its own: a solenoid that stays on gets hot and burns out. `LedWiz` switches everything off when it is opened and when it is dropped. That does not happen when the program is killed or hangs; the `guard` module has a second process for that. If the computer itself hangs, an output can stay on.

## Linux

Access to the board takes a udev rule. Put this in `/etc/udev/rules.d/70-ledwiz.rules` and plug the board in again:

```text
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="fafa", ATTRS{idProduct}=="00f?", TAG+="uaccess"
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="20a0", ATTRS{manufacturer}=="*[Zz]ebs[Bb]oards*", TAG+="uaccess"
```

It is also in [udev/70-ledwiz.rules](https://github.com/francisdb/ledwiz-rs/blob/main/udev/70-ledwiz.rules).

## Thanks

[libdof](https://github.com/jsm174/libdof), the DirectOutput of Visual Pinball on Linux and macOS, showed how to talk to the board: its LED-Wiz driver and its `ledwiz_test` were read before this crate was written. To drive a whole cabinet from a table, with many kinds of boards, use libdof.

## License

MIT, see [LICENSE](https://github.com/francisdb/ledwiz-rs/blob/main/LICENSE).
