use embassy_rp::peripherals::FLASH;
use embassy_rp::{
    Peri,
    dma::{self, ChannelInstance},
    flash::{Async, Flash},
    interrupt::typelevel::Binding,
};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use pico::FLASH_SIZE;
use sequential_storage::{
    cache::{Cache, Uncached},
    map::{MapConfig, MapStorage},
};
use serde::de::DeserializeOwned;
use serde_json_core::{de, ser};
use static_cell::StaticCell;

use crate::{Irqs, pico};

const TRANSACTION_BUFFER_SIZE: usize = 4096;

#[repr(u8)]
#[derive(Copy, Clone)]
pub enum FlashKey {
    WifiCredentials = 0,
}

type FlashCache = Cache<Uncached, Uncached, Uncached, u8>;
type FlashStorage = Flash<'static, FLASH, Async, FLASH_SIZE>;
type FlashMap = MapStorage<u8, FlashStorage, FlashCache>;

#[derive(Clone, Copy)]
pub struct FlashDriver {
    flash_storage: &'static Mutex<CriticalSectionRawMutex, FlashMap>,
}

impl FlashDriver {
    pub async fn new<D>(fp: Peri<'static, FLASH>, dma: Peri<'static, D>) -> Self
    where
        D: ChannelInstance,
        Irqs: Binding<D::Interrupt, dma::InterruptHandler<D>>,
    {
        static FLASH: StaticCell<Mutex<CriticalSectionRawMutex, FlashMap>> = StaticCell::new();

        let flash = Flash::new(fp, dma, Irqs);
        let cfg_storage = MapStorage::<u8, _, _>::new(
            flash,
            const { MapConfig::new(pico::CFG_FLASH_RANGE) },
            Cache::new_uncached(),
        );

        let flash_storage = FLASH.init(Mutex::new(cfg_storage));

        return Self { flash_storage };
    }

    pub async fn read_flash<T: DeserializeOwned>(
        &self,
        key: FlashKey,
    ) -> Result<(T, usize), de::Error> {
        let mut flash = self.flash_storage.lock().await;
        let mut buf = [0u8; TRANSACTION_BUFFER_SIZE];
        let bytes: Option<&[u8]> = match flash.fetch_item(&mut buf, &(key as u8)).await {
            Ok(res) => res,
            Err(_) => return Err(de::Error::CustomError),
        };

        match bytes {
            Some(item_bytes) => {
                return serde_json_core::from_slice::<T>(&item_bytes);
            }
            None => {
                return Err(serde_json_core::de::Error::CustomError);
            }
        };
    }

    pub async fn write_flash<'a, T: serde::Serialize + core::fmt::Debug>(
        &self,
        key: FlashKey,
        item: T,
    ) -> Result<(), ser::Error> {
        let mut flash = self.flash_storage.lock().await;

        let mut buf = [0u8; TRANSACTION_BUFFER_SIZE];
        let len: usize = match serde_json_core::to_slice(&item, &mut buf) {
            Ok(len) => len,
            Err(_) => return Err(serde_json_core::ser::Error::BufferFull),
        };

        let mut storage_buf = [0u8; TRANSACTION_BUFFER_SIZE];
        match flash
            .store_item(&mut storage_buf, &(key as u8), &&buf[..len])
            .await
        {
            Ok(_) => log::info!("Wrote configuration to flash {:?}", item),
            Err(e) => {
                log::error!("Failed to write to flash with error {:?}", e);
                return Err(serde_json_core::ser::Error::BufferFull);
            }
        };

        Ok(())
    }
}
