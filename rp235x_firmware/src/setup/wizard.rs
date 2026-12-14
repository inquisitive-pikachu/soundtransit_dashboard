use core::net::Ipv4Addr;

use embassy_executor::Spawner;
use embassy_net::tcp::TcpSocket;
use embassy_net::{Config, Ipv4Cidr, StackResources, StaticConfigV4};
use embassy_rp::flash::{Async, Flash};
use embassy_rp::peripherals::{FLASH, TRNG};
use embassy_rp::trng::Trng;
use embassy_time::Duration;
use heapless::Vec;
use sequential_storage::cache::{Cache, Uncached};
use sequential_storage::map::MapStorage;
use serde::{Deserialize, Serialize};
use static_cell::StaticCell;

use crate::pico;

const MAX_SSID_OR_PWD_LENGTH: usize = 128;
const CFG_STORAGE_KEY: u8 = 0;

#[derive(Serialize, Deserialize, Debug)]
pub struct DashboardConfig {
    pub wifi: WifiCredentials,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct WifiCredentials {
    pub ssid: heapless::String<MAX_SSID_OR_PWD_LENGTH>,
    pub pwd: heapless::String<MAX_SSID_OR_PWD_LENGTH>,
}

// 2. Background task for the embassy-net TCP/IP stack Runner
#[embassy_executor::task]
async fn net_task(mut runner: embassy_net::Runner<'static, cyw43::NetDriver<'static>>) -> ! {
    runner.run().await
}

async fn bootstrap_dashboard_config(
    spawner: &Spawner,
    net_device: cyw43::NetDriver<'static>,
    ctrl: &mut cyw43::Control<'static>,
    storage: &mut MapStorage<
        u8,
        Flash<'_, FLASH, Async, { pico::FLASH_SIZE }>,
        Cache<Uncached, Uncached, Uncached, u8>,
    >,
    rng: &mut Trng<'static, TRNG>,
) -> Option<DashboardConfig> {
    ctrl.start_ap_wpa2("rpi_st_setup", "seattle_orca", 6).await;

    let config = Config::ipv4_static(StaticConfigV4 {
        address: Ipv4Cidr::new(Ipv4Addr::new(192, 168, 4, 1), 24),
        dns_servers: Vec::new(),
        gateway: None,
    });
    static RESOURCES: StaticCell<StackResources<3>> = StaticCell::new();

    let mut bytes = [0u8; 8];
    rng.fill_bytes(&mut bytes).await;
    let random_seed = u64::from_le_bytes(bytes);

    let (stack, runner) = embassy_net::new(
        net_device,
        config,
        RESOURCES.init(StackResources::new()),
        random_seed,
    );

    spawner.must_spawn(net_task(runner));

    // Even this may be too much, this is just to communicate the ssid and password
    let mut rx_buffer = [0u8; 1024];
    let mut tx_buffer = [0u8; 1024];
    let mut buf = [0u8; 1024];

    let cfg: DashboardConfig;

    loop {
        ctrl.gpio_set(0, true).await;

        let mut socket = TcpSocket::new(stack, &mut rx_buffer, &mut tx_buffer);
        socket.set_timeout(Some(Duration::from_secs(5)));

        if let Err(e) = socket.accept(80).await {
            log::error!("Error accepting TCP Connection: {:?}", e);
        }

        let n = socket.read(&mut buf).await.unwrap();

        cfg = match serde_json_core::from_slice(&buf[..n]) {
            Ok((res, _)) => res,
            Err(e) => {
                log::error!("Failed to parse credentials from request: {:?}", e);
                continue;
            }
        };

        socket.close();
        socket.flush().await.unwrap();

        break;
    }

    let mut cfg_buf = [0u8; 4096];
    let json_len: usize = match serde_json_core::to_slice(&cfg, &mut cfg_buf) {
        Ok(len) => {
            log::info!("Successfully parsed configuration from client");
            len
        },
        Err(e) => {
            log::error!(
                "Failed to parse configuration from wizard with error: {:?}",
                e
            );
            return None;
        }
    };

    let mut storage_buf = [0u8; 4096];
    match storage
        .store_item(&mut storage_buf, &CFG_STORAGE_KEY, &&cfg_buf[..json_len])
        .await
    {
        Ok(_) => log::info!("Successfully stored configuration to flash: {:?}", cfg),
        Err(e) => {
            log::error!("Failed to store configuration to flash with error: {:?}", e)
        }
    };
    
    ctrl.close_ap().await;
    return Some(cfg);
}

pub async fn setup_dashboard_config(
    spawner: &Spawner,
    net_device: cyw43::NetDriver<'static>,
    ctrl: &mut cyw43::Control<'static>,
    storage: &mut MapStorage<
        u8,
        Flash<'_, FLASH, Async, { pico::FLASH_SIZE }>,
        Cache<Uncached, Uncached, Uncached, u8>,
    >,
    rng: &mut Trng<'static, TRNG>,
) -> Option<DashboardConfig> {
    let mut buf = [0u8; 4096];
    let bytes: Option<&[u8]> = match storage.fetch_item(&mut buf, &CFG_STORAGE_KEY).await {
        Ok(res) => res,
        Err(e) => {
            log::error!("Failed to read configuration from flash with error {:?}", e);
            return None
        }
    };

    match bytes {
        Some(cfg_bytes) => {
            log::info!("Using stored configuration from flash");
            let (res, _) = serde_json_core::from_slice(&cfg_bytes).unwrap_or((None, 0usize));
            return res;
        },
        None => {
            log::warn!("No existing configuration found. Bootstrapping...");
            return bootstrap_dashboard_config(spawner, net_device, ctrl, storage, rng).await
        }
    };
}
