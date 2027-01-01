use crate::drivers::cyw43::{BleDriver, Cyw43Driver};
use crate::drivers::flash::{self, FlashDriver, FlashKey};
use crate::pico::{BLE_CONNECTIONS_MAX, BLE_CTRL_SLOTS, BLE_L2CAP_CHANNELS_MAX};
use bt_hci::controller::ExternalController;
use cyw43::JoinOptions;
use cyw43::bluetooth::{BtDriver, Error};
use embassy_executor::Spawner;
use embassy_futures::select::{Either, select};
use embassy_net::tcp::TcpSocket;
use embassy_net::{Config, Ipv4Cidr, StackResources, StaticConfigV4};
use embassy_rp::flash::{Async, Flash};
use embassy_rp::peripherals::{FLASH, TRNG};
use embassy_rp::trng::Trng;
use embassy_time::{Duration, Timer};
use heapless::Vec;
use sequential_storage::cache::{Cache, Uncached};
use sequential_storage::map::MapStorage;
use serde::{Deserialize, Serialize};
use static_cell::StaticCell;
use trouble_host::peripheral::Peripheral;
use trouble_host::prelude::{DefaultPacketPool, Runner};
use trouble_host::{Address, Host, HostResources};

const MAX_SSID_OR_PWD_LENGTH: usize = 128;
const CFG_STORAGE_KEY: u8 = 0;

pub struct SetupWizard {
    wifi: WifiCredentials,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct WifiCredentials {
    pub ssid: heapless::String<MAX_SSID_OR_PWD_LENGTH>,
    pub pwd: heapless::String<MAX_SSID_OR_PWD_LENGTH>,
}

#[embassy_executor::task]
async fn ble_server_task(mut ble_driver: BleDriver, storage: FlashDriver) -> ! {
    loop {
        match select(
            ble_driver.runner.run(),
            ble_setup_wizard(&mut ble_driver.peripheral, storage),
        )
        .await
        {
            Either::First(Err(e)) => {
                log::error!("BLE host stack failed with error {:?}. ", e);
            }
            Either::Second(Err(e)) => {
                log::error!("BLE task failed with error {:?}", e);
            }
            Either::First(Ok(())) => {
                log::warn!("BLE host stack quit unexpectedly without errors")
            }
            Either::Second(Ok(())) => {
                log::warn!("BLE task quit unexpectedly without errors")
            }
        }
        Timer::after_secs(1);
    }
}

async fn ble_setup_wizard(
    peripheral: &mut Peripheral<
        'static,
        ExternalController<BtDriver<'static>, BLE_CTRL_SLOTS>,
        DefaultPacketPool,
    >,
    storage: FlashDriver,
) -> Result<(), Error> {
    loop {}
}

impl SetupWizard {
    pub async fn new(spawner: &Spawner, ble_driver: BleDriver, flash: FlashDriver) -> Self {
        let (wifi, _) = flash
            .read_flash::<WifiCredentials>(FlashKey::WifiCredentials)
            .await
            .unwrap();

        spawner.must_spawn(ble_server_task(ble_driver, flash));
        
        return Self { wifi };
    }
}
