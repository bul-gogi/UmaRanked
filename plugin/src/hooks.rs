use crate::client;
use crate::config::unix_timestamp;
use crate::extract::{extract_room_match, ExtractOutcome};
use crate::il2cpp::*;
use crate::log;
use crate::reflection::convert_object_to_value;
use std::collections::HashSet;
use std::ffi::CStr;
use std::mem::transmute;
use std::ptr;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

pub static mut ORIG_GET_SIM_DATA_BASE64: usize = 0;
pub static mut ORIG_GET_RACE_TRACK_ID: usize = 0;

static SIM_DATA_OFFSET: AtomicI32 = AtomicI32::new(-1);
static LAST_SEEN_RACE_PTR: AtomicUsize = AtomicUsize::new(0);
static LAST_SEEN_SIM_PTR: AtomicUsize = AtomicUsize::new(0);

type GetSimDataBase64Fn =
    unsafe extern "C" fn(*mut RawIl2CppObject, *const RawMethodInfo) -> *mut RawIl2CppObject;
type GetRaceTrackIdFn = unsafe extern "C" fn(*mut RawIl2CppObject, *const RawMethodInfo) -> i32;

pub unsafe fn cache_sim_data_offset(race_info_class: *mut RawIl2CppClass) -> bool {
    let mut iter = ptr::null_mut();
    loop {
        let field = FN_CLASS_GET_FIELDS.unwrap()(race_info_class, &mut iter);
        if field.is_null() {
            break;
        }
        let name_ptr = FN_FIELD_GET_NAME.unwrap()(field);
        if name_ptr.is_null() {
            continue;
        }
        if CStr::from_ptr(name_ptr).to_string_lossy() == "<SimDataBase64>k__BackingField" {
            let offset = FN_FIELD_GET_OFFSET.unwrap()(field) as i32;
            SIM_DATA_OFFSET.store(offset, Ordering::Release);
            log!("Cached RaceInfo.SimDataBase64 offset={offset}");
            return true;
        }
    }
    log!("Could not find <SimDataBase64>k__BackingField on Gallop.RaceInfo");
    false
}

pub unsafe extern "C" fn get_sim_data_base64_hook(
    this: *mut RawIl2CppObject,
    method: *const RawMethodInfo,
) -> *mut RawIl2CppObject {
    let ret = if ORIG_GET_SIM_DATA_BASE64 != 0 {
        let orig: GetSimDataBase64Fn = transmute(ORIG_GET_SIM_DATA_BASE64);
        orig(this, method)
    } else {
        ptr::null_mut()
    };
    inspect_race_info(this);
    ret
}

pub unsafe extern "C" fn get_race_track_id_hook(
    this: *mut RawIl2CppObject,
    method: *const RawMethodInfo,
) -> i32 {
    let ret = if ORIG_GET_RACE_TRACK_ID != 0 {
        let orig: GetRaceTrackIdFn = transmute(ORIG_GET_RACE_TRACK_ID);
        orig(this, method)
    } else {
        0
    };
    inspect_race_info(this);
    ret
}

unsafe fn inspect_race_info(this: *mut RawIl2CppObject) {
    if this.is_null() {
        return;
    }

    let offset = SIM_DATA_OFFSET.load(Ordering::Acquire);
    if offset < 0 {
        return;
    }

    let klass = FN_OBJECT_GET_CLASS.unwrap()(this);
    if klass.is_null() || !class_name(klass).contains("RaceInfo") {
        return;
    }

    let race_addr = this as usize;
    let sim_ptr = *((race_addr as isize + offset as isize) as *const usize);
    if sim_ptr == 0 {
        return;
    }

    if LAST_SEEN_RACE_PTR.load(Ordering::Acquire) == race_addr
        && LAST_SEEN_SIM_PTR.load(Ordering::Acquire) == sim_ptr
    {
        return;
    }

    let domain = FN_DOMAIN_GET.unwrap()();
    let mut thread = FN_THREAD_CURRENT.unwrap()();
    let mut attached = false;
    if thread.is_null() && !domain.is_null() {
        thread = FN_THREAD_ATTACH.unwrap()(domain);
        attached = !thread.is_null();
    }
    if thread.is_null() {
        return;
    }

    let outcome = std::panic::catch_unwind(|| {
        let mut visited = HashSet::new();
        let raw = convert_object_to_value(this, 0, &mut visited);
        extract_room_match(raw, unix_timestamp(), env!("CARGO_PKG_VERSION"))
    });

    if attached {
        FN_THREAD_DETACH.unwrap()(thread);
    }

    match outcome {
        Ok(ExtractOutcome::Matched(submission)) => {
            LAST_SEEN_RACE_PTR.store(race_addr, Ordering::Release);
            LAST_SEEN_SIM_PTR.store(sim_ptr, Ordering::Release);
            log!(
                "Captured RoomMatch simHash={} runners={}",
                submission.sim_hash,
                submission.runners.len()
            );
            client::submit_match(submission);
        }
        Ok(ExtractOutcome::IgnoredRaceType) => {
            LAST_SEEN_RACE_PTR.store(race_addr, Ordering::Release);
            LAST_SEEN_SIM_PTR.store(sim_ptr, Ordering::Release);
        }
        Ok(ExtractOutcome::NotReady) => {}
        Err(_) => {
            log!("Panic while inspecting RaceInfo at {race_addr:#x}");
        }
    }
}
