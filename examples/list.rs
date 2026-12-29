//! Lists the boards that are plugged in, without sending them anything.

fn main() -> ledwiz::Result<()> {
    let devices = ledwiz::find()?;
    if devices.is_empty() {
        println!("No LED-Wiz found.");
    }
    for device in devices {
        let users = device.users();
        println!("{device} at {}, in use by {users:?}", device.path);
    }
    Ok(())
}
