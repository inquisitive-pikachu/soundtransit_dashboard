use cyw43::aligned_bytes;
use cyw43_pio::{DEFAULT_CLOCK_DIVIDER, PioSpi};
use embassy_executor::Spawner;
use embassy_rp::gpio::{Level, Output};
use embassy_rp::peripherals::{DMA_CH0, PIN_23, PIN_24, PIN_25, PIN_29, PIO0};
use embassy_rp::pio::Pio;
use embassy_rp::{Peri, dma};
use static_cell::StaticCell;

use crate::Irqs;

static STATE: StaticCell<cyw43::State> = StaticCell::new();

pub struct Cyw43Resources {
    pub pwr: Peri<'static, PIN_23>,
    pub dio: Peri<'static, PIN_24>,
    pub cs: Peri<'static, PIN_25>,
    pub clk: Peri<'static, PIN_29>,
    pub pio0: Peri<'static, PIO0>,
    pub dma0: Peri<'static, DMA_CH0>,
    pub irq: Irqs,
}

#[embassy_executor::task]
async fn cyw43_task(
    runner: cyw43::Runner<'static, cyw43::SpiBus<Output<'static>, PioSpi<'static, PIO0, 0>>>,
) -> ! {
    runner.run().await
}

pub async fn init_cyw43_chip(
    spawner: &Spawner,
    resources: Cyw43Resources,
) -> cyw43::Control<'static> {
    let Cyw43Resources {
        pwr,
        dio,
        cs,
        clk,
        pio0,
        dma0,
        irq,
    } = resources;

    // 1. Load the firmware and CLM blobs (ensure 4-byte alignment)
    let fw = aligned_bytes!("../../include/cyw43-firmware/43439A0.bin");
    let clm = aligned_bytes!("../../include/cyw43-firmware/43439A0_clm.bin");
    let nvram = aligned_bytes!("../../include/cyw43-firmware/nvram_rp2040.bin");

    // 2. Configure the power and SPI pins for the CYW43439 on Pico W
    let pwr = Output::new(pwr, Level::Low);
    let cs = Output::new(cs, Level::High);
    let mut pio = Pio::new(pio0, irq);
    let dma_ch = dma::Channel::new(dma0, irq);
    let spi = PioSpi::new(
        &mut pio.common,
        pio.sm0,
        DEFAULT_CLOCK_DIVIDER,
        pio.irq0,
        cs,
        dio, // DIO
        clk, // CLK
        dma_ch,
    );

    // 3. Create the driver state and initialize the device
    let state = STATE.init(cyw43::State::new());
    let (_net_device, mut control, runner) = cyw43::new(state, pwr, spi, fw, nvram).await;

    // 4. Spawn the background runner task (must be running before control.init)
    spawner.must_spawn(cyw43_task(runner));

    // 5. Initialize the Wi-Fi controller with the CLM regulatory data
    control.init(clm).await;
    control
        .set_power_management(cyw43::PowerManagementMode::PowerSave)
        .await;

    return control;
}
