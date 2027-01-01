use crate::pico::{BLE_CONNECTIONS_MAX, BLE_CTRL_SLOTS, BLE_L2CAP_CHANNELS_MAX, FLASH_SIZE};
use bt_hci::controller::ExternalController;
use cyw43::bluetooth::BtDriver;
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
use trouble_host::prelude::{DefaultPacketPool, Runner};
use trouble_host::{Address, Error, Host, HostResources};



#[derive(Serialize, Deserialize, Debug)]
pub struct DashboardConfig {
    pub wifi: WifiCredentials,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct WifiCredentials {
    pub ssid: heapless::String<MAX_SSID_OR_PWD_LENGTH>,
    pub pwd: heapless::String<MAX_SSID_OR_PWD_LENGTH>,
}

#[embassy_executor::task]
pub async fn ble_server_task(
    bt_ctrl: ExternalController<BtDriver<'static>, BLE_CTRL_SLOTS>,
    storage: MapStorage<
        u8,
        Flash<'static, FLASH, Async, FLASH_SIZE>,
        Cache<Uncached, Uncached, Uncached, u8>,
    >,
) -> ! {
    let address: Address = Address::random([0xff, 0x8f, 0x1a, 0x05, 0xe4, 0xff]);

    loop {
        let mut resources: HostResources<
            DefaultPacketPool,
            BLE_CONNECTIONS_MAX,
            BLE_L2CAP_CHANNELS_MAX,
        > = HostResources::new();
        let stack = trouble_host::new(bt_ctrl, &mut resources).set_random_address(address);
        let Host {
            peripheral,
            mut runner,
            ..
        } = stack.build();

        match select(runner.run(), ble_config_server()).await {
            Either::First(Err(e)) => {
                log::error!(
                    "BLE host stack failed with error {:?}. Resetting bluetooth in 1s...",
                    e
                );
            }
            Either::First(Ok(())) => {
                log::warn!("BLE host stack quit unexpectedly without errors. Restarting in 1s")
            }
            Either::Second(Err(e)) => {
                log::error!(
                    "BLE service failed with error {:?}. Resetting bluetooth in 1s...",
                    e
                )
            }
            Either::Second(Ok(())) => {
                log::warn!("BLE service quit unexpectedly without errors. Restarting in 1s")
            }
        }

        Timer::after_secs(1);
    }
}

async fn ble_config_server(
    storage: &mut MapStorage<
        u8,
        Flash<'_, FLASH, Async, FLASH_SIZE>,
        Cache<Uncached, Uncached, Uncached, u8>,
    >,
) -> Result<(), Error> {
    let n = socket.read(&mut buf).await.unwrap();

    cfg = match serde_json_core::from_slice(&buf[..n]) {
        Ok((res, _)) => res,
        Err(e) => {
            log::error!("Failed to parse credentials from request: {:?}", e);
        }
    };

    return Ok(());
}

pub async fn setup_dashboard_config(
    spawner: &Spawner,
    bt: ExternalController<BtDriver<'static>, BLE_CTRL_SLOTS>,
    storage: &mut MapStorage<
        u8,
        Flash<'_, FLASH, Async, FLASH_SIZE>,
        Cache<Uncached, Uncached, Uncached, u8>,
    >,
    rng: &mut Trng<'static, TRNG>,
) -> Option<DashboardConfig> {
    let mut buf = [0u8; 4096];
    let bytes: Option<&[u8]> = match storage.fetch_item(&mut buf, &CFG_STORAGE_KEY).await {
        Ok(res) => res,
        Err(e) => {
            log::error!("Failed to read configuration from flash with error {:?}", e);
            return None;
        }
    };

    match bytes {
        Some(cfg_bytes) => {
            log::info!("Using stored configuration from flash");
            let (res, _) = serde_json_core::from_slice(&cfg_bytes).unwrap_or((None, 0usize));
            return res;
        }
        None => {
            log::warn!("No existing configuration found. Bootstrapping...");
            return bootstrap_dashboard_config(spawner, bt, storage, rng).await;
        }
    };
}
