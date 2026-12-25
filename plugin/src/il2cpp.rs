use core::ffi::{c_char, c_void};
use std::ffi::CStr;
use std::mem::transmute;
use std::ptr;

pub type RawIl2CppObject = c_void;
pub type RawIl2CppArray = c_void;
pub type RawIl2CppClass = c_void;
pub type RawFieldInfo = c_void;
pub type RawMethodInfo = c_void;
pub type RawIl2CppType = c_void;
pub type RawIl2CppImage = c_void;
pub type RawIl2CppAssembly = c_void;
pub type RawIl2CppDomain = c_void;
pub type RawIl2CppThread = c_void;

pub const FIELD_ATTRIBUTE_STATIC: u32 = 0x0010;
pub const FIELD_ATTRIBUTE_LITERAL: u32 = 0x0040;

pub type FnDomainGet = unsafe extern "C" fn() -> *mut RawIl2CppDomain;
pub type FnDomainGetAssemblies =
    unsafe extern "C" fn(*mut RawIl2CppDomain, *mut usize) -> *mut *const RawIl2CppAssembly;
pub type FnAssemblyGetImage = unsafe extern "C" fn(*const RawIl2CppAssembly) -> *mut RawIl2CppImage;
pub type FnImageGetName = unsafe extern "C" fn(*const RawIl2CppImage) -> *const c_char;
pub type FnClassFromName = unsafe extern "C" fn(
    *const RawIl2CppImage,
    *const c_char,
    *const c_char,
) -> *mut RawIl2CppClass;
pub type FnClassGetFields =
    unsafe extern "C" fn(*mut RawIl2CppClass, *mut *mut c_void) -> *mut RawFieldInfo;
pub type FnClassGetParent = unsafe extern "C" fn(*mut RawIl2CppClass) -> *mut RawIl2CppClass;
pub type FnClassGetName = unsafe extern "C" fn(*mut RawIl2CppClass) -> *const c_char;
pub type FnClassIsEnum = unsafe extern "C" fn(*mut RawIl2CppClass) -> bool;
pub type FnClassIsValueType = unsafe extern "C" fn(*mut RawIl2CppClass) -> bool;
pub type FnClassValueSize = unsafe extern "C" fn(*mut RawIl2CppClass, *mut u32) -> i32;
pub type FnClassGetElementClass = unsafe extern "C" fn(*mut RawIl2CppClass) -> *mut RawIl2CppClass;
pub type FnClassGetMethodFromName =
    unsafe extern "C" fn(*mut RawIl2CppClass, *const c_char, i32) -> *mut RawMethodInfo;
pub type FnFieldGetName = unsafe extern "C" fn(*mut RawFieldInfo) -> *const c_char;
pub type FnFieldGetType = unsafe extern "C" fn(*mut RawFieldInfo) -> *mut RawIl2CppType;
pub type FnFieldGetOffset = unsafe extern "C" fn(*mut RawFieldInfo) -> usize;
pub type FnFieldGetFlags = unsafe extern "C" fn(*mut RawFieldInfo) -> u32;
pub type FnFieldStaticGetValue = unsafe extern "C" fn(*mut RawFieldInfo, *mut c_void);
pub type FnTypeGetType = unsafe extern "C" fn(*mut RawIl2CppType) -> i32;
pub type FnClassFromType = unsafe extern "C" fn(*mut RawIl2CppType) -> *mut RawIl2CppClass;
pub type FnObjectGetClass = unsafe extern "C" fn(*mut RawIl2CppObject) -> *mut RawIl2CppClass;
pub type FnArrayLength = unsafe extern "C" fn(*mut RawIl2CppArray) -> u32;
pub type FnThreadCurrent = unsafe extern "C" fn() -> *mut RawIl2CppThread;
pub type FnThreadAttach = unsafe extern "C" fn(*mut RawIl2CppDomain) -> *mut RawIl2CppThread;
pub type FnThreadDetach = unsafe extern "C" fn(*mut RawIl2CppThread);

pub static mut FN_DOMAIN_GET: Option<FnDomainGet> = None;
pub static mut FN_DOMAIN_GET_ASSEMBLIES: Option<FnDomainGetAssemblies> = None;
pub static mut FN_ASSEMBLY_GET_IMAGE: Option<FnAssemblyGetImage> = None;
pub static mut FN_IMAGE_GET_NAME: Option<FnImageGetName> = None;
pub static mut FN_CLASS_FROM_NAME: Option<FnClassFromName> = None;
pub static mut FN_CLASS_GET_FIELDS: Option<FnClassGetFields> = None;
pub static mut FN_CLASS_GET_PARENT: Option<FnClassGetParent> = None;
pub static mut FN_CLASS_GET_NAME: Option<FnClassGetName> = None;
pub static mut FN_CLASS_IS_ENUM: Option<FnClassIsEnum> = None;
pub static mut FN_CLASS_IS_VALUETYPE: Option<FnClassIsValueType> = None;
pub static mut FN_CLASS_VALUE_SIZE: Option<FnClassValueSize> = None;
pub static mut FN_CLASS_GET_ELEMENT_CLASS: Option<FnClassGetElementClass> = None;
pub static mut FN_CLASS_GET_METHOD_FROM_NAME: Option<FnClassGetMethodFromName> = None;
pub static mut FN_FIELD_GET_NAME: Option<FnFieldGetName> = None;
pub static mut FN_FIELD_GET_TYPE: Option<FnFieldGetType> = None;
pub static mut FN_FIELD_GET_OFFSET: Option<FnFieldGetOffset> = None;
pub static mut FN_FIELD_GET_FLAGS: Option<FnFieldGetFlags> = None;
pub static mut FN_FIELD_STATIC_GET_VALUE: Option<FnFieldStaticGetValue> = None;
pub static mut FN_TYPE_GET_TYPE: Option<FnTypeGetType> = None;
pub static mut FN_CLASS_FROM_TYPE: Option<FnClassFromType> = None;
pub static mut FN_OBJECT_GET_CLASS: Option<FnObjectGetClass> = None;
pub static mut FN_ARRAY_LENGTH: Option<FnArrayLength> = None;
pub static mut FN_THREAD_CURRENT: Option<FnThreadCurrent> = None;
pub static mut FN_THREAD_ATTACH: Option<FnThreadAttach> = None;
pub static mut FN_THREAD_DETACH: Option<FnThreadDetach> = None;

pub unsafe fn init_il2cpp_methods<F>(resolve: F) -> bool
where
    F: Fn(*const c_char) -> *mut c_void,
{
    let mut all_ok = true;
    macro_rules! load {
        ($dst:expr, $name:expr) => {{
            let ptr = resolve($name.as_ptr());
            $dst = transmute(ptr);
            all_ok &= !ptr.is_null();
        }};
    }

    load!(FN_DOMAIN_GET, c"il2cpp_domain_get");
    load!(FN_DOMAIN_GET_ASSEMBLIES, c"il2cpp_domain_get_assemblies");
    load!(FN_ASSEMBLY_GET_IMAGE, c"il2cpp_assembly_get_image");
    load!(FN_IMAGE_GET_NAME, c"il2cpp_image_get_name");
    load!(FN_CLASS_FROM_NAME, c"il2cpp_class_from_name");
    load!(FN_CLASS_GET_FIELDS, c"il2cpp_class_get_fields");
    load!(FN_CLASS_GET_PARENT, c"il2cpp_class_get_parent");
    load!(FN_CLASS_GET_NAME, c"il2cpp_class_get_name");
    load!(FN_CLASS_IS_ENUM, c"il2cpp_class_is_enum");
    load!(FN_CLASS_IS_VALUETYPE, c"il2cpp_class_is_valuetype");
    load!(FN_CLASS_VALUE_SIZE, c"il2cpp_class_value_size");
    load!(FN_CLASS_GET_ELEMENT_CLASS, c"il2cpp_class_get_element_class");
    load!(FN_CLASS_GET_METHOD_FROM_NAME, c"il2cpp_class_get_method_from_name");
    load!(FN_FIELD_GET_NAME, c"il2cpp_field_get_name");
    load!(FN_FIELD_GET_TYPE, c"il2cpp_field_get_type");
    load!(FN_FIELD_GET_OFFSET, c"il2cpp_field_get_offset");
    load!(FN_FIELD_GET_FLAGS, c"il2cpp_field_get_flags");
    load!(FN_FIELD_STATIC_GET_VALUE, c"il2cpp_field_static_get_value");
    load!(FN_TYPE_GET_TYPE, c"il2cpp_type_get_type");
    load!(FN_CLASS_FROM_TYPE, c"il2cpp_class_from_type");
    load!(FN_OBJECT_GET_CLASS, c"il2cpp_object_get_class");
    load!(FN_ARRAY_LENGTH, c"il2cpp_array_length");
    load!(FN_THREAD_CURRENT, c"il2cpp_thread_current");
    load!(FN_THREAD_ATTACH, c"il2cpp_thread_attach");
    load!(FN_THREAD_DETACH, c"il2cpp_thread_detach");

    all_ok
}

pub unsafe fn find_image_by_name(name: &str) -> *mut RawIl2CppImage {
    let domain = FN_DOMAIN_GET.unwrap()();
    if domain.is_null() {
        return ptr::null_mut();
    }

    let mut count = 0usize;
    let assemblies = FN_DOMAIN_GET_ASSEMBLIES.unwrap()(domain, &mut count);
    if assemblies.is_null() {
        return ptr::null_mut();
    }

    for i in 0..count {
        let assembly = *assemblies.add(i);
        if assembly.is_null() {
            continue;
        }
        let image = FN_ASSEMBLY_GET_IMAGE.unwrap()(assembly);
        if image.is_null() {
            continue;
        }
        let image_name_ptr = FN_IMAGE_GET_NAME.unwrap()(image);
        if image_name_ptr.is_null() {
            continue;
        }
        let image_name = CStr::from_ptr(image_name_ptr).to_string_lossy();
        if image_name.eq_ignore_ascii_case(name)
            || image_name
                .trim_end_matches(".dll")
                .eq_ignore_ascii_case(name)
        {
            return image;
        }
    }

    ptr::null_mut()
}

pub unsafe fn find_game_image() -> Option<(&'static str, *mut RawIl2CppImage)> {
    for name in ["umamusume", "Assembly-CSharp", "Gallop"] {
        let image = find_image_by_name(name);
        if !image.is_null() {
            return Some((name, image));
        }
    }
    None
}

pub unsafe fn get_class_from_image(
    image: *mut RawIl2CppImage,
    namespace: *const c_char,
    name: *const c_char,
) -> *mut RawIl2CppClass {
    if image.is_null() {
        return ptr::null_mut();
    }
    FN_CLASS_FROM_NAME.unwrap()(image, namespace, name)
}

pub unsafe fn method_addr(method: *mut RawMethodInfo) -> usize {
    if method.is_null() {
        0
    } else {
        *(method as *const usize)
    }
}

pub unsafe fn find_method_addr_by_name(
    klass: *mut RawIl2CppClass,
    name: *const c_char,
    arg_count: i32,
) -> usize {
    if klass.is_null() {
        return 0;
    }
    let method = FN_CLASS_GET_METHOD_FROM_NAME.unwrap()(klass, name, arg_count);
    method_addr(method)
}

pub unsafe fn class_name(klass: *mut RawIl2CppClass) -> String {
    if klass.is_null() {
        return String::new();
    }
    let ptr = FN_CLASS_GET_NAME.unwrap()(klass);
    if ptr.is_null() {
        return String::new();
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
}
