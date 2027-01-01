use bt_hci::controller::ExternalController;
use cortex_m::singleton;
use cyw43::aligned_bytes;
use cyw43::bluetooth::BtDriver;
use cyw43_pio::{DEFAULT_CLOCK_DIVIDER, PioSpi};
use embassy_executor::Spawner;
use embassy_rp::dma::ChannelInstance;
use embassy_rp::gpio::{Level, Output};
use embassy_rp::interrupt::typelevel::Binding;
use embassy_rp::peripherals::{PIN_23, PIN_24, PIN_25, PIN_29, PIO0};
use embassy_rp::pio::Pio;
use embassy_rp::{Peri, dma};
use static_cell::StaticCell;
use trouble_host::prelude::DefaultPacketPool;
use trouble_host::{Address, HostResources};

use crate::Irqs;
use crate::pico::BLE_CTRL_SLOTS;

/**
 * Types to make certain function definations and types more readable / generic elsewhere
 */
pub type Cyw43Pio = PIO0;

pub struct Cyw43Driver {
    pub net_driver: cyw43::NetDriver<'static>,
    pub bt_driver: ExternalController<BtDriver<'static>, BLE_CTRL_SLOTS>,
    pub ctrl: cyw43::Control<'static>,
}

// See Section 2.1. Pico 2 W pinout in the datasheet for why we use these pins
// https://pip-assets.raspberrypi.com/categories/1088-raspberry-pi-pico-2-w/documents/RP-008304-DS-4-pico-2-w-datasheet.pdf
pub struct Cyw43Resources<'d, D: ChannelInstance> {
    // OP wireless power on signal
    pub pwr: Peri<'d, PIN_23>,

    // OP wireless power on signal
    pub dio: Peri<'d, PIN_24>,

    // OP wireless SPI CS - when high also enables GPIO29 ADC pin to read VSYS
    pub cs: Peri<'d, PIN_25>,

    // OP/IP wireless SPI CLK/ADC mode (ADC3) to measure VSYS/3
    pub clk: Peri<'d, PIN_29>,

    // Choice for which PIO runs the wifi task
    pub pio: Pio<'d, Cyw43Pio>,

    // Which DMA will be used by the cyw43 wireless chip
    pub dma: Peri<'d, D>,

    // IRQs that hold the interrupt handlers for PIO and DMAs
    pub irq: Irqs,
}

#[embassy_executor::task]
async fn cyw43_task(
    runner: cyw43::Runner<'static, cyw43::SpiBus<Output<'static>, PioSpi<'static, PIO0, 0>>>,
) -> ! {
    runner.run().await
}

impl Cyw43Driver {
    pub async fn new<D>(spawner: &Spawner, resources: Cyw43Resources<'static, D>) -> Self
    where
        D: ChannelInstance,
        Irqs: Binding<D::Interrupt, dma::InterruptHandler<D>>,
    {
        // Static memory that will be used for the entire program lifecycle by the cyw43 chip once initialized
        static STATE: StaticCell<cyw43::State> = StaticCell::new();

        let Cyw43Resources {
            pwr,
            dio,
            cs,
            clk,
            mut pio,
            dma,
            irq,
        } = resources;

        // We need to manually load the wifi firmware from embassy-rp upstream onto the RAM
        // I think this is a licensing thing with cyw43 firmware redistribution lol
        let fw = aligned_bytes!("../../cyw43-firmware/43439A0.bin");
        let clm = aligned_bytes!("../../cyw43-firmware/43439A0_clm.bin");
        let nvram = aligned_bytes!("../../cyw43-firmware/nvram_rp2040.bin");
        let bt = aligned_bytes!("../../cyw43-firmware/43439A0_btfw.bin");

        // These are hardware level pins from the rp235x, this is just how we init it based on the manual
        let pwr = Output::new(pwr, Level::Low);
        let cs = Output::new(cs, Level::High);
        let dma_ch = dma::Channel::new(dma, irq);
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

        // We create a new static state which will be used forever by the background processes
        // We also create a bluetooth handler here so we can have the setup wizard always running in the background
        let state = STATE.init(cyw43::State::new());
        let (net_driver, bt_driver, mut ctrl, runner) =
            cyw43::new_with_bluetooth(state, pwr, spi, fw, bt, nvram).await;
        let bt_driver = ExternalController::new(bt_driver);

        // Finally spawn all of the background tasks and return our initialized drivers
        spawner.must_spawn(cyw43_task(runner));
        ctrl.init(clm).await;

        ctrl.set_power_management(cyw43::PowerManagementMode::PowerSave)
            .await;

        return Self {
            net_driver,
            bt_driver,
            ctrl,
        };
    }
}
