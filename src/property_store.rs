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

pub fn value_of_name(name: &[u8]) -> Option<Vec<u8>> {
    store()
        .properties
        .get(name)
        .map(|property| property.value.clone())
}

pub fn names() -> Vec<Vec<u8>> {
    store().properties.keys().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDED: [(&str, &str); 16] = [
        ("ro.build.version.sdk", profile::SDK),
        ("ro.build.version.release", profile::RELEASE),
        ("ro.build.version.codename", profile::CODENAME),
        ("ro.build.fingerprint", profile::FINGERPRINT),
        ("ro.build.display.id", profile::DISPLAY_ID),
        ("ro.product.brand", profile::BRAND),
        ("ro.product.manufacturer", profile::MANUFACTURER),
        ("ro.product.model", profile::MODEL),
        ("ro.product.device", profile::DEVICE),
        ("ro.product.name", profile::PRODUCT),
        ("ro.product.board", profile::BOARD),
        ("ro.hardware", profile::HARDWARE),
        ("ro.product.cpu.abi", profile::CPU_ABI),
        ("ro.product.cpu.abilist", profile::CPU_ABI),
        ("dalvik.vm.heapsize", "512m"),
        ("dalvik.vm.heapgrowthlimit", "256m"),
    ];

    #[test]
    fn seeded_properties_return_the_device_profile_values() {
        for (name, value) in SEEDED {
            assert_eq!(get(name).as_deref(), Some(value), "{name}");
        }
    }

    #[test]
    fn unknown_properties_return_none() {
        assert_eq!(get("winedroid.test.absent"), None);
        assert_eq!(get(""), None);
        assert_eq!(get("ro.build.version.sdk.extra"), None);
        assert_eq!(get("RO.BUILD.VERSION.SDK"), None);
    }

    #[test]
    fn repeated_reads_return_the_same_value() {
        let first = get("ro.build.fingerprint");
        let second = get("ro.build.fingerprint");
        assert_eq!(first, second);
        assert_eq!(first.as_deref(), Some(profile::FINGERPRINT));
    }

    #[test]
    fn timezone_property_mirrors_the_host_zone() {
        assert_eq!(get("persist.sys.timezone"), host_system::time_zone_id());
    }

    #[test]
    fn insert_and_remove_round_trip_through_the_store() {
        let name = b"winedroid.test.round_trip";
        insert(name, b"value");
        assert_eq!(get("winedroid.test.round_trip").as_deref(), Some("value"));
        assert!(names().contains(&name.to_vec()));
        remove(name);
        assert_eq!(get("winedroid.test.round_trip"), None);
        assert!(!names().contains(&name.to_vec()));
    }

    #[test]
    fn info_is_absent_until_set_and_value_of_finds_the_address() {
        let name = b"winedroid.test.info";
        insert(name, b"payload");
        assert_eq!(info(name), None);
        set_info(name, 0x5749_4e45);
        assert_eq!(info(name), Some(0x5749_4e45));
        assert_eq!(value_of(0x5749_4e45).as_deref(), Some(&b"payload"[..]));
        set_info(name, 0);
        assert_eq!(info(name), None);
        remove(name);
        assert_eq!(value_of(0x5749_4e45), None);
    }

    #[test]
    fn ordered_names_sort_seeded_properties_by_token_length_then_token_bytes() {
        let listing = ordered_names();
        let seeded: Vec<&str> = listing
            .iter()
            .map(String::as_str)
            .filter(|name| SEEDED.iter().any(|(seeded, _)| seeded == name))
            .collect();
        let mut expected: Vec<&str> = SEEDED.iter().map(|(name, _)| *name).collect();
        expected.sort_by_key(|name| tokens(name.as_bytes()));
        assert_eq!(seeded, expected);
    }
}
