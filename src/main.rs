#![no_std]
#![no_main]

mod drivers;

use defmt_rtt as _;
use embassy_rp::{
    bind_interrupts, dma,
    peripherals::{DMA_CH0, PIO0, USB},
    pio, usb,
};
use panic_probe as _;

use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};

use crate::drivers::cyw43::Cyw43Resources;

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
    DMA_IRQ_0 => dma::InterruptHandler<DMA_CH0>;
    USBCTRL_IRQ => usb::InterruptHandler<USB>;
});

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    drivers::usb::init_usb_device(&spawner, p.USB).await;
    let mut control = drivers::cyw43::init_cyw43_chip(
        &spawner,
        Cyw43Resources {
            pwr: p.PIN_23,
            dio: p.PIN_24,
            cs: p.PIN_25,
            clk: p.PIN_29,
            pio0: p.PIO0,
            dma0: p.DMA_CH0,
            irq: Irqs,
        },
    )
    .await;

    // Example: Turn on the onboard LED (connected to CYW43 GPIO 0)
    control.gpio_set(0, true).await;

    let delay = Duration::from_millis(250);
    loop {
        log::info!("led on!");
        control.gpio_set(0, true).await;
        Timer::after(delay).await;

        log::info!("led off!");
        control.gpio_set(0, false).await;
        Timer::after(delay).await;
    }
}
