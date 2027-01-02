use embassy_executor::Spawner;
use embassy_rp::{Peri, peripherals::USB, usb};
use embassy_usb::{
    Config, UsbDevice,
    class::cdc_acm::{self, CdcAcmClass},
};
use rp_usb_reset::build_usb_builder;

use crate::{Irqs, make_static};

#[derive(Clone, Copy)]
pub struct UsbDriver {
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

impl UsbDriver {
    /**
     * Create a new instance of the USB driver which enabled serial logging over USB device
     * and allows for pico-tool hot reloads of the firmware
     */
    pub async fn new(spawner: &Spawner, usb: Peri<'static, USB>) -> Self {
        let driver = usb::Driver::new(usb, Irqs);

        // Use Raspberry Pi VID (0x2e8a) and a valid PID (e.g., 0x000a or 0x000f)
        let mut config = Config::new(0x2e8a, 0x000a);
        config.manufacturer = Some("Raspberry Pi");
        config.product = Some("Pico 2w");

        // Set up USB serial number - incredibly important for picotool
        let chip_id = embassy_rp::otp::get_chipid().unwrap_or(0);
        let serial_string: heapless::String<16> = heapless::format!("{:016X}", chip_id).unwrap();
        let serial = make_static!(heapless::String<16>, serial_string);
        config.serial_number = Some(serial);

        // Set up serial logging over USB
        let mut builder = build_usb_builder!(driver, config);
        let cdc_state = make_static!(cdc_acm::State<'static>, cdc_acm::State::new());
        let cdc_acm_class = CdcAcmClass::new(&mut builder, cdc_state, 64);
        let usb = builder.build();

        spawner.must_spawn(usb_task(usb));
        spawner.must_spawn(logger_task(cdc_acm_class));

        return Self { _serial: serial };
    }
}
