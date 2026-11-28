mod helpers;
mod missing_support;

use std::path::{Path, PathBuf};

mod activity_window;
mod android_content_provider;
mod android_content_resources;
mod android_content_storage;
mod android_context_services;
mod android_graphics;
mod android_handler_message;
mod android_layout_menu;
mod android_lru_cache;
mod android_platform_misc;
mod android_text_image;
mod android_uri_builder;
mod android_uri_matcher;
mod android_view_core;
mod android_widget_adapters;
mod androidx_lifecycle_work;
mod androidx_runtime_widget;
mod bootstrap_fields;
mod class_new_instance_contract;
mod component_enabled_state;
mod content_storage_smoke;
mod coroutine_contract;
mod file_observer_contract;
mod generic_signature_contract;
mod input;
mod java_box_locale;
mod java_concurrency_atomic;
mod java_core_runtime;
mod java_io;
mod java_json_collection_extra;
mod java_lists;
mod java_maps;
mod java_math_util;
mod java_net;
mod java_properties;
mod java_reflection;
mod java_regex_util;
mod java_sets_collections;
mod java_string_text;
mod java_zip;
mod proxy_contract;
mod remove_if_contract;
mod runtime_core;
mod sqlite_security;
mod static_bootstrap;
mod third_party_runtime;
mod writer_contract;

#[test]
fn installed_runtime_dir_only_applies_to_installed_source_apk() {
    assert_eq!(
        super::installed_runtime_dir(Path::new("/tmp/winedroid/apps/com.example/source.apk")),
        Some(PathBuf::from("/tmp/winedroid/apps/com.example/runtime"))
    );
    assert_eq!(
        super::installed_runtime_dir(Path::new("/tmp/winedroid/apps/com.example/base.apk")),
        None
    );
    assert_eq!(super::installed_runtime_dir(Path::new("source.apk")), None);
}
