#![allow(non_snake_case)]

mod client;
mod config;
mod extract;
mod hooks;
mod il2cpp;
mod plugin_api;
mod reflection;

use crate::config::init_config;
use crate::hooks::{
    cache_sim_data_offset, get_race_track_id_hook, get_sim_data_base64_hook,
    ORIG_GET_RACE_TRACK_ID, ORIG_GET_SIM_DATA_BASE64,
};
use crate::il2cpp::{find_game_image, find_method_addr_by_name, get_class_from_image, init_il2cpp_methods};
use crate::plugin_api::{hook, store_vtable, vtable, InitResult, Vtable};

#[no_mangle]
pub extern "C" fn hachimi_init(vtable_ptr: *const Vtable, version: i32) -> InitResult {
    if vtable_ptr.is_null() || version < 2 {
        return InitResult::Error;
    }
    store_vtable(vtable_ptr);
    init()
}

fn init() -> InitResult {
    if let Err(e) = init_config() {
        log!("Config init failed: {e}");
        return InitResult::Error;
    }

    log!("Initialized v{}", env!("CARGO_PKG_VERSION"));
    if client::is_dev_hmac_key() {
        log!("Warning: built with zero dev HMAC key");
    }

    let vt = vtable();
    unsafe {
        if !init_il2cpp_methods(|name| (vt.il2cpp_resolve_symbol)(name)) {
            log!("Failed to resolve required IL2CPP exports");
            return InitResult::Error;
        }
    }

    std::thread::spawn(|| unsafe {
        install_hooks();
    });

    InitResult::Ok
}

unsafe fn install_hooks() {
    let Some((image_name, image)) = find_game_image() else {
        log!("Could not locate game assembly image");
        return;
    };
    log!("Using assembly image {image_name}");

    let race_info = get_class_from_image(image, c"Gallop".as_ptr(), c"RaceInfo".as_ptr());
    if race_info.is_null() {
        log!("Could not find Gallop.RaceInfo");
        return;
    }

    if !cache_sim_data_offset(race_info) {
        return;
    }

    let mut installed = 0u8;

    let sim_getter = find_method_addr_by_name(race_info, c"get_SimDataBase64".as_ptr(), 0);
    if sim_getter != 0 {
        if let Some(orig) = hook(sim_getter, get_sim_data_base64_hook as *const () as usize) {
            ORIG_GET_SIM_DATA_BASE64 = orig;
            installed += 1;
            log!("Hooked Gallop.RaceInfo.get_SimDataBase64");
        } else {
            log!("Failed to hook Gallop.RaceInfo.get_SimDataBase64");
        }
    } else {
        log!("Gallop.RaceInfo.get_SimDataBase64 not found");
    }

    let track_getter = find_method_addr_by_name(race_info, c"get_RaceTrackId".as_ptr(), 0);
    if track_getter != 0 {
        if let Some(orig) = hook(track_getter, get_race_track_id_hook as *const () as usize) {
            ORIG_GET_RACE_TRACK_ID = orig;
            installed += 1;
            log!("Hooked Gallop.RaceInfo.get_RaceTrackId");
        } else {
            log!("Failed to hook Gallop.RaceInfo.get_RaceTrackId");
        }
    } else {
        log!("Gallop.RaceInfo.get_RaceTrackId not found");
    }

    if installed == 0 {
        log!("No RaceInfo hooks installed");
    }
}
