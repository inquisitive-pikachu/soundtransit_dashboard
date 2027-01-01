#![no_std]
#![no_main]

mod drivers;
mod pico;
mod setup;

use cyw43::JoinOptions;
use defmt_rtt as _;
use embassy_rp::{
    bind_interrupts, dma,
    peripherals::{DMA_CH0, DMA_CH1, PIO0, TRNG, USB},
    pio::{self, Pio},
    trng::{self, Trng},
    usb,
};
use panic_probe as _;

use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};

use crate::{
    drivers::{
        cyw43::{Cyw43Driver, Cyw43Resources, Led},
        flash::FlashDriver,
        usb::UsbDriver,
    },
    setup::wizard::SetupWizard,
};

// Program metadata for `picotool info`.
#[unsafe(link_section = ".bi_entries")]
#[used]
pub static PICOTOOL_ENTRIES: [embassy_rp::binary_info::EntryAddr; 4] = [
    embassy_rp::binary_info::rp_program_name!(c"SoundTransit Bus Dashboard"),
    embassy_rp::binary_info::rp_program_description!(c"Save Your Time"),
    embassy_rp::binary_info::rp_cargo_version!(),
    embassy_rp::binary_info::rp_program_build_attribute!(),
];

// interrupt types are available via https://docs.embassy.dev/embassy-rp/git/rp2040/interrupt/typelevel/index.html
bind_interrupts!(struct Irqs {
    PIO0_IRQ_0 => pio::InterruptHandler<PIO0>;
    DMA_IRQ_0 => dma::InterruptHandler<DMA_CH0>, dma::InterruptHandler<DMA_CH1>;
    USBCTRL_IRQ => usb::InterruptHandler<USB>;
    TRNG_IRQ => trng::InterruptHandler<TRNG>;
});

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());
    let pio = Pio::new(p.PIO0, Irqs);

    let usb = UsbDriver::new(&spawner, p.USB).await;
    let flash = FlashDriver::new(p.FLASH, p.DMA_CH1).await;
    let mut cyw43 = Cyw43Driver::new(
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

    let wizard = SetupWizard::new(&spawner, cyw43.ble_driver, flash).await;

    let delay = Duration::from_millis(250);
    loop {
        log::info!("led on!");
        cyw43.blink(Led::On).await;
        Timer::after(delay).await;

        log::info!("led off!");
        cyw43.blink(Led::On).await;
        Timer::after(delay).await;
    }
}
