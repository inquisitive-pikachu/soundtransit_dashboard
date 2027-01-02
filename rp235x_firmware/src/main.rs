#![no_std]
#![no_main]

use defmt_rtt as _;
use embassy_rp::pio::Pio;
use panic_probe as _;

use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};

use rp235x_firmware::{
    Irqs,
    drivers::{
        cyw43::{Cyw43Driver, Cyw43Resources, Led},
        flash::FlashDriver,
        usb::UsbDriver,
    },
    setup::wizard::SetupWizard,
};

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    // Standard setup
    let p = embassy_rp::init(Default::default());
    let pio = Pio::new(p.PIO0, Irqs);

    // Custom Drivers
    let _ = UsbDriver::new(&spawner, p.USB).await;
    let flash = FlashDriver::new(p.FLASH, p.DMA_CH1).await;
    let cyw43 = Cyw43Driver::new(
        &spawner,
        Cyw43Resources {
            pwr: p.PIN_23,
            dio: p.PIN_24,
            cs: p.PIN_25,
            clk: p.PIN_29,
            pio: pio,
            dma: p.DMA_CH0,
            irq: Irqs,
        },
    )
    .await;

    // BT Configuration Process
    let wizard = SetupWizard::new(&spawner, cyw43.clone(), flash).await;
    wizard.reload_config().await;

    // Main App
    let delay = Duration::from_millis(250);
    loop {
        log::info!("led on!");
        cyw43.blink(Led::On).await;
        Timer::after(delay).await;

        log::info!("led off!");
        cyw43.blink(Led::Off).await;
        Timer::after(delay).await;
    }
}
