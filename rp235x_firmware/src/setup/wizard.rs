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
async fn ble_server_task(mut cyw43: Cyw43Driver, storage: FlashDriver) -> ! {
    loop {
        cyw43.run_ble_task(ble_server_task, storage);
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
    pub async fn new(spawner: &Spawner, cyw43: Cyw43Driver, flash: FlashDriver) -> Self {
        let (wifi, _) = flash
            .read_flash::<WifiCredentials>(FlashKey::WifiCredentials)
            .await
            .unwrap();

        spawner.must_spawn(ble_server_task(cyw43, flash));
        
        return Self { wifi };
    }
}
