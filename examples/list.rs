//! Lists the boards that are plugged in, without sending them anything. Also
//! a Pinscape controller that presents itself as an LED-Wiz.

fn main() -> ledwiz::Result<()> {
    let devices = ledwiz::find()?;
    if devices.is_empty() {
        println!("No LED-Wiz found.");
    }
    for device in devices {
        let users = device.users();
        println!(
            "{device} by {} ({:04x}:{:04x}) at {}, Pinscape: {}, in use by {users:?}",
            device.maker,
            device.vendor_id,
            device.product_id,
            device.path,
            device.is_pinscape(),
        );
    }
    Ok(())
}
