use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::device_profile as profile;
use crate::host_system;

pub struct Property {
    pub info: usize,
    pub value: Vec<u8>,
}

struct Store {
    properties: BTreeMap<Vec<u8>, Property>,
}

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

fn tokens(name: &[u8]) -> Vec<(usize, Vec<u8>)> {
    name.split(|byte| *byte == b'.')
        .map(|token| (token.len(), token.to_vec()))
        .collect()
}

fn seed(store: &mut Store) {
    let mut entries: Vec<(&str, String)> = vec![
        ("ro.build.version.sdk", profile::SDK.into()),
        ("ro.build.version.release", profile::RELEASE.into()),
        ("ro.build.version.codename", profile::CODENAME.into()),
        ("ro.build.fingerprint", profile::FINGERPRINT.into()),
        ("ro.build.display.id", profile::DISPLAY_ID.into()),
        ("ro.product.brand", profile::BRAND.into()),
        ("ro.product.manufacturer", profile::MANUFACTURER.into()),
        ("ro.product.model", profile::MODEL.into()),
        ("ro.product.device", profile::DEVICE.into()),
        ("ro.product.name", profile::PRODUCT.into()),
        ("ro.product.board", profile::BOARD.into()),
        ("ro.hardware", profile::HARDWARE.into()),
        ("ro.product.cpu.abi", profile::CPU_ABI.into()),
        ("ro.product.cpu.abilist", profile::CPU_ABI.into()),
        ("dalvik.vm.heapsize", "512m".into()),
        ("dalvik.vm.heapgrowthlimit", "256m".into()),
    ];
    if let Some(zone) = host_system::time_zone_id() {
        entries.push(("persist.sys.timezone", zone));
    }
    for (name, value) in entries {
        store.properties.insert(
            name.as_bytes().to_vec(),
            Property {
                info: 0,
                value: value.into_bytes(),
            },
        );
    }
}

fn store() -> MutexGuard<'static, Store> {
    STORE
        .get_or_init(|| {
            let mut store = Store {
                properties: BTreeMap::new(),
            };
            seed(&mut store);
            Mutex::new(store)
        })
        .lock()
        .expect("property store")
}

pub fn get(name: &str) -> Option<String> {
    store()
        .properties
        .get(name.as_bytes())
        .map(|property| String::from_utf8_lossy(&property.value).into_owned())
}

pub fn insert(name: &[u8], value: &[u8]) {
    store().properties.insert(
        name.to_vec(),
        Property {
            info: 0,
            value: value.to_vec(),
        },
    );
}

pub fn remove(name: &[u8]) {
    store().properties.remove(name);
}

pub fn info(name: &[u8]) -> Option<usize> {
    store()
        .properties
        .get(name)
        .map(|property| property.info)
        .filter(|info| *info != 0)
}

pub fn set_info(name: &[u8], address: usize) {
    if let Some(property) = store().properties.get_mut(name) {
        property.info = address;
    }
}

pub fn ordered() -> Vec<(usize, Vec<u8>)> {
    // cite: bionic prop_area.cpp#foreach_property
    let store = store();
    let mut listing: Vec<(&Vec<u8>, &Property)> = store.properties.iter().collect();
    listing.sort_by_key(|(name, _)| tokens(name));
    listing
        .into_iter()
        .map(|(name, property)| (property.info, name.clone()))
        .collect()
}

pub fn ordered_names() -> Vec<String> {
    ordered()
        .into_iter()
        .map(|(_, name)| String::from_utf8_lossy(&name).into_owned())
        .collect()
}

pub fn value_of(info: usize) -> Option<Vec<u8>> {
    store()
        .properties
        .values()
        .find(|property| property.info == info)
        .map(|property| property.value.clone())
}

pub fn names() -> Vec<Vec<u8>> {
    store().properties.keys().cloned().collect()
}
