use embassy_executor::Spawner;
use embassy_rp::{Peri, peripherals::USB, usb};
use embassy_usb::{
    Config, UsbDevice,
    class::cdc_acm::{CdcAcmClass, State},
};
use rp_usb_reset::build_usb_builder;
use static_cell::StaticCell;

use crate::Irqs;

static SERIAL: StaticCell<heapless::String<16>> = StaticCell::new();

#[embassy_executor::task]
pub async fn usb_task(mut usb: UsbDevice<'static, usb::Driver<'static, USB>>) -> ! {
    usb.run().await
}

#[embassy_executor::task]
pub async fn logger_task(class: CdcAcmClass<'static, usb::Driver<'static, USB>>) -> ! {
    embassy_usb_logger::with_class!(1024, log::LevelFilter::Debug, class).await
}

pub async fn init_usb_device(spawner: &Spawner, usb: Peri<'static, USB>) {
    let driver = usb::Driver::new(usb, Irqs);

    let chip_id = embassy_rp::otp::get_chipid().unwrap_or(0);
    let serial_string: heapless::String<16> = heapless::format!("{:016X}", chip_id).unwrap();
    let serial: &'static str = SERIAL.init(serial_string).as_str();

    // 2. Use Raspberry Pi VID (0x2e8a) and a valid PID (e.g., 0x000a or 0x000f)
    let mut config = Config::new(0x2e8a, 0x000a);
    config.manufacturer = Some("Raspberry Pi");
    config.product = Some("Pico 2w");
    config.serial_number = Some(serial);

    let mut builder = build_usb_builder!(driver, config);

    // 2. Add your CDC-ACM serial / logger class to the SAME builder
    static CDC_STATE: StaticCell<State> = StaticCell::new();
    let state = CDC_STATE.init(State::new());
    let class = CdcAcmClass::new(&mut builder, state, 64);

    // 3. Build the single composite USB device and spawn it
    let usb = builder.build();

    spawner.must_spawn(usb_task(usb));
    spawner.must_spawn(logger_task(class));
}
