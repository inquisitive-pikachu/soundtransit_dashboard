use crate::{BT_CONNECTIONS_MAX, BT_CTRL_SLOTS, BT_L2CAP_CHANNELS_MAX};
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
use embassy_rp::pio::{Instance, Pio};
use embassy_rp::{Peri, dma};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use trouble_host::peripheral::Peripheral;
use trouble_host::prelude::DefaultPacketPool;
use trouble_host::{Address, Host, HostResources, Stack};

use crate::drivers::flash::FlashDriver;
use crate::{CYW43_PIO, Irqs, make_static};

/* ----------------------------------------------------------------------------
 * Types internal to this module to make certain function definitions more 
 * readable
 * ----------------------------------------------------------------------------
 */
type BtController = ExternalController<BtDriver<'static>, BT_CTRL_SLOTS>;
type BtHostResources = HostResources<DefaultPacketPool, BT_CONNECTIONS_MAX, BT_L2CAP_CHANNELS_MAX>;
type BtStack = Stack<'static, BtController, DefaultPacketPool>;
type BtHost = Host<'static, BtController, DefaultPacketPool>;
type Control = Mutex<CriticalSectionRawMutex, cyw43::Control<'static>>;
type Bluetooth = Mutex<CriticalSectionRawMutex, BtHost>;
type Network = Mutex<CriticalSectionRawMutex, cyw43::NetDriver<'static>>;

/* ----------------------------------------------------------------------------
 * Types used outside this module to make certain function definations more 
 * readable
 * ----------------------------------------------------------------------------
 */
pub type BtPeripheral = Peripheral<'static, BtController, DefaultPacketPool>;

#[derive(Clone, Copy)]
pub struct Cyw43Driver {
    _net_driver: &'static Network,
    ble_driver: &'static Bluetooth,
    ctrl: &'static Control,
}

/**
 * Enum to express turning the cyw43 LED on or off
 */
pub enum Led {
    On,
    Off,
}

/** 
 * See Section 2.1. Pico 2 W pinout in the datasheet for why we use these pins
 * https://pip-assets.raspberrypi.com/categories/1088-raspberry-pi-pico-2-w/documents/RP-008304-DS-4-pico-2-w-datasheet.pdf
 */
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
    pub pio: Pio<'d, CYW43_PIO>,

    // Which DMA will be used by the cyw43 wireless chip
    pub dma: Peri<'d, D>,

    // IRQs that hold the interrupt handlers for PIO and DMAs
    pub irq: Irqs,
}

/**
 * Task which runs indefinately in the background with the cyw43 stack
 */
#[embassy_executor::task]
async fn cyw43_task(
    runner: cyw43::Runner<'static, cyw43::SpiBus<Output<'static>, PioSpi<'static, PIO0, 0>>>,
) -> ! {
    runner.run().await
}

impl Cyw43Driver {
    /**
     * Creates a new Cyw43 instance using the hardware pin definitions and the given DMA
     */
    pub async fn new<D>(spawner: &Spawner, resources: Cyw43Resources<'static, D>) -> Self
    where
        D: ChannelInstance,
        Irqs: Binding<D::Interrupt, dma::InterruptHandler<D>>,
    {
        let Cyw43Resources {
            pwr,
            dio,
            cs,
            clk,
            mut pio,
            dma,
            irq,
        } = resources;

        // Manually load the firmware, licensing am I right?
        let fw = aligned_bytes!("../../cyw43-firmware/43439A0.bin");
        let clm = aligned_bytes!("../../cyw43-firmware/43439A0_clm.bin");
        let nvram = aligned_bytes!("../../cyw43-firmware/nvram_rp2040.bin");
        let bt = aligned_bytes!("../../cyw43-firmware/43439A0_btfw.bin");

        // Set up the core of the cyw43 chip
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

        let state = make_static!(cyw43::State, cyw43::State::new());
        let (net_driver, bt_driver, mut ctrl, runner) =
            cyw43::new_with_bluetooth(state, pwr, spi, fw, bt, nvram).await;
        
        ctrl.init(clm).await;
        ctrl.set_power_management(cyw43::PowerManagementMode::PowerSave)
            .await;

        spawner.must_spawn(cyw43_task(runner));

        // Set up bluetooth stack
        let address: Address = Address::random([0xff, 0x8f, 0x1a, 0x05, 0xe4, 0xff]);
        let bt_driver = ExternalController::new(bt_driver);
        let resources = make_static!(BtHostResources, HostResources::new());
        let stack = make_static!(
            BtStack,
            trouble_host::new(bt_driver, resources).set_random_address(address)
        );
        let ble_driver = stack.build();

        // Everything gets a static cell for sharing :)
        let net_driver = make_static!(Network, Mutex::new(net_driver));
        let ble_driver = make_static!(Bluetooth, Mutex::new(ble_driver));
        let ctrl = make_static!(Control, Mutex::new(ctrl));

        return Self {
            _net_driver: net_driver,
            ble_driver,
            ctrl,
        };
    }

    /**
     * Blink the onboard LED either on or off
     * 
     * ### Arguments
     * 
     * * `led` - LED enum indicating to turn it off or on
     * 
     * ### Returns 
     * 
     * Nothing
     */
    pub async fn blink(&self, led: Led) {
        let mut ctrl = self.ctrl.lock().await;
        match led {
            Led::On => ctrl.gpio_set(0, true).await,
            Led::Off => ctrl.gpio_set(0, false).await,
        }
    }

    /**
     * Attempt to connect to a wifi network given credentials
     * 
     * ### Arguments
     * 
     * * `wifi` - WifiCrednetials struct providing ssid and password strings
     * 
     * ### Returns 
     * 
     * Result indicating sucess or error during the join
     */
    pub async fn connect_wifi(&self, wifi: &WifiCredentials) -> Result<(), JoinError> {
        let mut ctrl = self.ctrl.lock().await;
        return ctrl
            .join(&wifi.ssid, JoinOptions::new(wifi.pwd.as_bytes()))
            .await;
    }

    /**
     * Run a function as a ble task which takes in flash and a BLE peripheral
     * 
     * ### Arguments
     * 
     * * `task` - The task to run alongside the trouble BLE runner 
     * * `storage` - Provided to the task to write configuration to memory
     * 
     * ### Returns
     * 
     * Should never return. If returned indicates an unexpected interrupt of the process
     */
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
