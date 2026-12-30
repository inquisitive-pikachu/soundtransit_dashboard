use cyw43::{aligned_bytes, bluetooth};
use cyw43_pio::{DEFAULT_CLOCK_DIVIDER, PioSpi};
use embassy_executor::Spawner;
use embassy_rp::adc::Channel;
use embassy_rp::gpio::{Level, Output};
use embassy_rp::peripherals::{DMA_CH0, PIN_23, PIN_24, PIN_25, PIN_29, PIO0};
use embassy_rp::pio::Pio;
use embassy_rp::{Peri, PeripheralType, dma};
use static_cell::StaticCell;

use crate::Irqs;

static STATE: StaticCell<cyw43::State> = StaticCell::new();

// See Section 2.1. Pico 2 W pinout in the datasheet for why we use these pins
// https://pip-assets.raspberrypi.com/categories/1088-raspberry-pi-pico-2-w/documents/RP-008304-DS-4-pico-2-w-datasheet.pdf
pub struct Cyw43Resources<'d, T> where T: PeripheralType {
    // OP wireless power on signal
    pub pwr: Peri<'d, PIN_23>,

    // OP wireless power on signal
    pub dio: Peri<'d, PIN_24>,

    // OP wireless SPI CS - when high also enables GPIO29 ADC pin to read VSYS
    pub cs: Peri<'d, PIN_25>,

    // OP/IP wireless SPI CLK/ADC mode (ADC3) to measure VSYS/3
    pub clk: Peri<'d, PIN_29>,

    // Arbitrary chocie for which PIO runs the
    pub pio: Peri<'d, T>,

    // Arbitrary choice for which DMA to use
    pub dma: Peri<'d, ChannelInstance>,

    // IRQs that hold the interrupt handlers for PIO and DMAs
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
    resources: Cyw43Resources<'static>,
) -> (cyw43::NetDriver<'static>, bluetooth::BtDriver<'static>, cyw43::Control<'static>) {
    let Cyw43Resources {
        pwr,
        dio,
        cs,
        clk,
        pio,
        dma,
        irq,
    } = resources;

    // 1. Load the firmware and CLM blobs (ensure 4-byte alignment)
    let fw = aligned_bytes!("../../cyw43-firmware/43439A0.bin");
    let clm = aligned_bytes!("../../cyw43-firmware/43439A0_clm.bin");
    let nvram = aligned_bytes!("../../cyw43-firmware/nvram_rp2040.bin");
    let bt = aligned_bytes!("../../cyw43-firmware/43439A0_btfw.bin");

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
        dio,
        clk,
        dma_ch,
    );

    // 3. Create the driver state and initialize the device
    let state = STATE.init(cyw43::State::new());
    let (net_device, bt_device, mut control, runner) = cyw43::new_with_bluetooth(state, pwr, spi, fw, bt, nvram).await;

    // 4. Spawn the background runner task (must be running before control.init)
    spawner.must_spawn(cyw43_task(runner));

    // 5. Initialize the Wi-Fi controller with the CLM regulatory data
    control.init(clm).await;
    control
        .set_power_management(cyw43::PowerManagementMode::PowerSave)
        .await;

    return (net_device, bt_device, control);
}
