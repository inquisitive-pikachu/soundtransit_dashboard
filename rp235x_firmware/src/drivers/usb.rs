use embassy_executor::Spawner;
use embassy_rp::{Peri, peripherals::USB, usb};
use embassy_usb::{
    Config, UsbDevice,
    class::cdc_acm::{self, CdcAcmClass},
};
use rp_usb_reset::build_usb_builder;
use static_cell::StaticCell;

use crate::Irqs;

#[derive(Clone, Copy)]
pub struct UsbDriver {
    // God given serial of the pico, has to match the hardware level or breaks pico-tool
    _serial: &'static heapless::String<16>,
}

/**
 * Spawn the background task to allow pico-tool to force flash the pico without manual BOOTSEL mode
 */
#[embassy_executor::task]
pub async fn usb_task(mut usb: UsbDevice<'static, usb::Driver<'static, USB>>) -> ! {
    usb.run().await
}

/**
 * Spawn the background task to output debug logs to serial USB so we can see whats going on
 */
#[embassy_executor::task]
pub async fn logger_task(class: CdcAcmClass<'static, usb::Driver<'static, USB>>) -> ! {
    embassy_usb_logger::with_class!(1024, log::LevelFilter::Debug, class).await
}

/**
 * The purpose of this is to manually set up USB serial output alongside configuring the
 * USB device to actually be recognized by pico-tool in such a way that the force flash option
 * actually works and allows us to do a flash without unplugging the device and physically
 * putting it into BOOTSEL mode which is super annoying for development.
 */
impl UsbDriver {
    pub async fn new(spawner: &Spawner, usb: Peri<'static, USB>) -> Self {
        static SERIAL_CELL: StaticCell<heapless::String<16>> = StaticCell::new();
        static CDC_STATE_CELL: StaticCell<cdc_acm::State<'static>> = StaticCell::new();

        let driver = usb::Driver::new(usb, Irqs);

        // Use Raspberry Pi VID (0x2e8a) and a valid PID (e.g., 0x000a or 0x000f)
        let mut config = Config::new(0x2e8a, 0x000a);
        config.manufacturer = Some("Raspberry Pi");
        config.product = Some("Pico 2w");

        // This is actually incredible fuckuing important on the rp235x, if not set or if set incorrectly
        // pico-tool will not be able to find the device and thus cannot have a tight `cargo flash-fw` loop
        // You would have to unplug, enter bootsel and then reflash which sucks
        let chip_id = embassy_rp::otp::get_chipid().unwrap_or(0);
        let serial_string: heapless::String<16> = heapless::format!("{:016X}", chip_id).unwrap();
        let serial = SERIAL_CELL.init(serial_string);
        config.serial_number = Some(serial);

        let mut builder = build_usb_builder!(driver, config);

        // This allows for serial usb debug logs through the same (only) USB connection on the pi pico
        let cdc_state = CDC_STATE_CELL.init(cdc_acm::State::new());
        let cdc_acm_class = CdcAcmClass::new(&mut builder, cdc_state, 64);

        // Build and spawn both of the tasks for the USB device
        let usb = builder.build();
        spawner.must_spawn(usb_task(usb));
        spawner.must_spawn(logger_task(cdc_acm_class));

        return Self { _serial: serial };
    }
}
