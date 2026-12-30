//! Shows the patterns on one output, for lights only:
//! `cargo run --example patterns 5`. With `--leave` after the number, it
//! ends with the light blinking.

use std::error::Error;
use std::time::Duration;

use ledwiz::Level;

const USAGE: &str = "usage: patterns OUTPUT [--leave], with the number of a light";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (output, leave) = match args.as_slice() {
        [output] => (output, false),
        [output, leave] if leave == "--leave" => (output, true),
        _ => return Err(USAGE.into()),
    };
    let output: usize = output.parse().map_err(|_| USAGE)?;

    let mut devices = ledwiz::find()?.into_iter();
    let device = devices.find(|d| !d.is_pinscape()).ok_or("no LED-Wiz")?;
    println!("{device}, output {output}");
    let mut board = device.open()?;
    for (name, level) in [
        ("sawtooth: up and down", Level::SAWTOOTH),
        ("blink: on and off", Level::BLINK),
        ("saw down: on, then down", Level::SAW_DOWN),
        ("saw up: up, then off", Level::SAW_UP),
    ] {
        for speed in [2, 7] {
            println!("{name}, speed {speed}");
            board.set_speed(speed)?;
            board.set(output, level)?;
            std::thread::sleep(Duration::from_secs(4));
        }
    }
    if leave {
        board.set_speed(4)?;
        board.set(output, Level::BLINK)?;
        board.off_on_drop(false);
        println!("It keeps blinking until something switches it off.");
    }
    Ok(())
}
