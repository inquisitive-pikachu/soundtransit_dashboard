use crate::drivers::cyw43::{BtPeripheral, Cyw43Driver};
use crate::drivers::flash::{FlashDriver, FlashKey};
use cyw43::bluetooth::Error;
use embassy_executor::Spawner;
use embassy_time::Timer;
use serde::{Deserialize, Serialize};

const MAX_SSID_OR_PWD_LENGTH: usize = 128;

pub struct SetupWizard {
    wifi: Option<WifiCredentials>,
    cyw43: Cyw43Driver,
    flash: FlashDriver,
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct WifiCredentials {
    pub ssid: heapless::String<MAX_SSID_OR_PWD_LENGTH>,
    pub pwd: heapless::String<MAX_SSID_OR_PWD_LENGTH>,
}

/**
 * Long running task used to receive updated configurations from the CLI and hot reload
 * them to the dashboard state
 */
#[embassy_executor::task]
async fn config_server_task(cyw43: Cyw43Driver, storage: FlashDriver) -> ! {
    loop {
        cyw43.run_ble_task(ble_setup_wizard, storage).await;
        Timer::after_secs(1).await;
    }
}

/**
 * Run alongside the BT runner process to parse data from the BT client
 * and store it in flash memory. Hot reloading after an update is completed
 */
async fn ble_setup_wizard(
    _peripheral: &mut BtPeripheral,
    _storage: FlashDriver,
) -> Result<(), Error> {
    loop {
        Timer::after_secs(1).await;
    }
}

impl SetupWizard {
    /**
     * Create a new SetupWizard to read / write configuration 
     * 
     * ## Arugments
     * * `cyw43` - Cyw43Driver which is used for the background BT process to receive config updates
     * * `flash` - FlashDriver which is used to read / write configuration to flash
     */
    pub async fn new(spawner: &Spawner, cyw43: Cyw43Driver, flash: FlashDriver) -> Self {
        let res = flash
            .read_flash::<WifiCredentials>(FlashKey::WifiCredentials)
            .await;

        let wifi = match res {
            Ok((wifi, _)) => Some(wifi),
            Err(e) => {
                log::error!("Failed to read credentials from flash with error {:?}", e);
                None
            }
        };

        spawner.must_spawn(config_server_task(cyw43.clone(), flash));

        return Self { wifi, cyw43, flash };
    }

    /**
     * Hot reload the configuration for wifi, stops, etc
     */
    pub async fn reload_config(&self) {
        // If given an incorrect login it seems to hang instead of erroring, which is why we use ADTs here
        if let Some(wifi) = &self.wifi {
            match self.cyw43.connect_wifi(&wifi).await {
                Ok(_) => log::info!("Successfully connected to network {}", wifi.ssid),
                Err(e) => log::warn!("Failed to join network {} with error {:?}", wifi.ssid, e),
            };
        }
    }
}
