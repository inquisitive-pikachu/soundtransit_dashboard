use crate::pico::{BT_CONNECTIONS_MAX, BT_CTRL_SLOTS, BT_L2CAP_CHANNELS_MAX};
use crate::setup::wizard::WifiCredentials;
use bt_hci::controller::ExternalController;
use cyw43::bluetooth::{BtDriver, Error};
use cyw43::{JoinError, JoinOptions, aligned_bytes};
use cyw43_pio::{DEFAULT_CLOCK_DIVIDER, PioSpi};
use embassy_executor::Spawner;
use embassy_futures::select::{Either, select};
use embassy_rp::dma::ChannelInstance;
use embassy_rp::gpio::{Level, Output};
use embassy_rp::interrupt::typelevel::Binding;
use embassy_rp::peripherals::{PIN_23, PIN_24, PIN_25, PIN_29, PIO0};
use embassy_rp::pio::Pio;
use embassy_rp::{Peri, dma};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use static_cell::StaticCell;
use trouble_host::peripheral::Peripheral;
use trouble_host::prelude::DefaultPacketPool;
use trouble_host::{Address, Host, HostResources, Stack};

use crate::Irqs;
use crate::drivers::flash::FlashDriver;

/**
 * Types to make certain function definations and types more readable / generic elsewhere in the module
 */
pub type Cyw43Pio = PIO0;

type BtController = ExternalController<BtDriver<'static>, BT_CTRL_SLOTS>;
type BtHostResources = HostResources<DefaultPacketPool, BT_CONNECTIONS_MAX, BT_L2CAP_CHANNELS_MAX>;
type BtStack = Stack<'static, BtController, DefaultPacketPool>;
type BtHost = Host<'static, BtController, DefaultPacketPool>;
type Control = Mutex<CriticalSectionRawMutex, cyw43::Control<'static>>;
type Bluetooth = Mutex<CriticalSectionRawMutex, BtHost>;
type Network = Mutex<CriticalSectionRawMutex, cyw43::NetDriver<'static>>;

pub type BtPeripheral = Peripheral<'static, BtController, DefaultPacketPool>;

#[derive(Clone, Copy)]
pub struct Cyw43Driver {
    _net_driver: &'static Network,
    ble_driver: &'static Bluetooth,
    ctrl: &'static Control,
}

pub enum Led {
    On,
    Off,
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
        static BLE_STACK: StaticCell<BtStack> = StaticCell::new();
        static HOST_RESOURCES: StaticCell<BtHostResources> = StaticCell::new();
        static NET_DRIVER: StaticCell<Network> = StaticCell::new();
        static BLUETOOTH_DRIVER: StaticCell<Bluetooth> = StaticCell::new();
        static CONTROL: StaticCell<Control> = StaticCell::new();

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

        let address: Address = Address::random([0xff, 0x8f, 0x1a, 0x05, 0xe4, 0xff]);
        let resources = HOST_RESOURCES.init(HostResources::new());
        let stack =
            BLE_STACK.init(trouble_host::new(bt_driver, resources).set_random_address(address));
        let ble_driver = stack.build();

        // Finally spawn all of the background tasks and return our initialized drivers
        spawner.must_spawn(cyw43_task(runner));
        ctrl.init(clm).await;

        ctrl.set_power_management(cyw43::PowerManagementMode::PowerSave)
            .await;

        let net_driver = NET_DRIVER.init(Mutex::new(net_driver));
        let ble_driver = BLUETOOTH_DRIVER.init(Mutex::new(ble_driver));
        let ctrl = CONTROL.init(Mutex::new(ctrl));

        return Self {
            _net_driver: net_driver,
            ble_driver,
            ctrl,
        };
    }

    pub async fn blink(&self, led: Led) {
        let mut ctrl = self.ctrl.lock().await;
        match led {
            Led::On => ctrl.gpio_set(0, true).await,
            Led::Off => ctrl.gpio_set(0, false).await,
        }
    }

    pub async fn connect_wifi(&self, wifi: &WifiCredentials) -> Result<(), JoinError> {
        let mut ctrl = self.ctrl.lock().await;
        return ctrl
            .join(&wifi.ssid, JoinOptions::new(wifi.pwd.as_bytes()))
            .await;
    }

    pub async fn run_ble_task(
        &self,
        mut task: impl AsyncFnMut(&mut BtPeripheral, FlashDriver) -> Result<(), Error>,
        storage: FlashDriver,
    ) {
        let mut ble_driver = self.ble_driver.lock().await;
        let Host {
            ref mut runner,
            ref mut peripheral,
            ..
        } = *ble_driver;

        match select(runner.run(), task(peripheral, storage)).await {
            Either::First(Err(e)) => {
                log::error!("BLE host stack failed with error {:?}. ", e);
            }
            Either::Second(Err(e)) => {
                log::error!("BLE task failed with error {:?}", e);
            }
            Either::First(Ok(())) => {
                log::warn!("BLE host stack quit unexpectedly without errors");
            }
            Either::Second(Ok(())) => {
                log::warn!("BLE task quit unexpectedly without errors");
            }
        }
    }
}
