//! The few services of the firmware that the program uses, written down from
//! the UEFI specification: tables of function pointers in a fixed order.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering::Relaxed};

pub type Handle = *mut c_void;
pub type Status = usize;
type Unused = usize;

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);

pub const GRAPHICS: Guid = Guid(0x9042a9de, 0x23dc, 0x4a38, [0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a]);
pub const PROCESSORS: Guid = Guid(0x3fdda605, 0xa76e, 0x4f46, [0xad, 0x29, 0x12, 0xf4, 0x53, 0x1b, 0x3d, 0x08]);

#[repr(C)]
pub struct SystemTable {
    head: [u64; 3],
    pub vendor: *const u16,
    pub revision: u32,
    in_handle: Handle,
    pub input: *mut TextInput,
    pub out_handle: Handle,
    pub output: *mut TextOutput,
    error_handle: Handle,
    pub error: *mut TextOutput,
    pub runtime: *mut RuntimeServices,
    pub boot: *mut BootServices,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Key {
    pub scan: u16,
    pub char: u16,
}

#[repr(C)]
pub struct TextInput {
    pub reset: extern "efiapi" fn(*mut TextInput, bool) -> Status,
    pub read: extern "efiapi" fn(*mut TextInput, *mut Key) -> Status,
    pub wait: Handle,
}

#[repr(C)]
pub struct TextOutput {
    reset: Unused,
    pub print: extern "efiapi" fn(*mut TextOutput, *const u16) -> Status,
    test: Unused,
    query_mode: Unused,
    set_mode: Unused,
    pub colour: extern "efiapi" fn(*mut TextOutput, usize) -> Status,
    pub clear: extern "efiapi" fn(*mut TextOutput) -> Status,
    set_cursor: Unused,
    pub show_cursor: extern "efiapi" fn(*mut TextOutput, bool) -> Status,
}

#[repr(C)]
pub struct RuntimeServices {
    head: [u64; 3],
    before: [Unused; 10],
    /// Kind 0 is a cold restart, 1 a warm one, 2 switches off.
    pub reset: extern "efiapi" fn(u32, Status, usize, *const c_void) -> !,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemoryRange {
    pub kind: u32,
    pub start: u64,
    virt: u64,
    pub pages: u64,
    pub flags: u64,
}
/// Kind of a `MemoryRange` that is free, and the one for a program's data.
pub const FREE_MEMORY: u32 = 7;
const PROGRAM_DATA: u32 = 2;

#[repr(C)]
pub struct BootServices {
    head: [u64; 3],
    tpl: [Unused; 2],
    pub allocate_pages: extern "efiapi" fn(u32, u32, usize, *mut u64) -> Status,
    free_pages: Unused,
    pub memory_map: extern "efiapi" fn(*mut usize, *mut u8, *mut usize, *mut usize, *mut u32) -> Status,
    pool: [Unused; 2],
    pub create_event: extern "efiapi" fn(u32, usize, *const c_void, *const c_void, *mut Handle) -> Status,
    set_timer: Unused,
    pub wait: extern "efiapi" fn(usize, *const Handle, *mut usize) -> Status,
    signal_event: Unused,
    close_event: Unused,
    pub check_event: extern "efiapi" fn(Handle) -> Status,
    install: [Unused; 3],
    pub interface: extern "efiapi" fn(Handle, *const Guid, *mut *mut c_void) -> Status,
    reserved: [Unused; 5],
    pub load_image: extern "efiapi" fn(bool, Handle, *const c_void, *const u8, usize, *mut Handle) -> Status,
    pub start_image: extern "efiapi" fn(Handle, *mut usize, *mut *mut u16) -> Status,
    images: [Unused; 4],
    pub stall: extern "efiapi" fn(usize) -> Status,
    pub watchdog: extern "efiapi" fn(usize, u64, usize, *const u16) -> Status,
    protocols: [Unused; 7],
    pub locate: extern "efiapi" fn(*const Guid, *const c_void, *mut *mut c_void) -> Status,
}

#[repr(C)]
pub struct GraphicsInfo {
    version: u32,
    pub width: u32,
    pub height: u32,
    format: u32,
    masks: [u32; 4],
    row: u32,
}

#[repr(C)]
pub struct GraphicsMode {
    pub count: u32,
    pub current: u32,
    pub info: *const GraphicsInfo,
}

#[repr(C)]
pub struct Graphics {
    pub query: extern "efiapi" fn(*mut Graphics, u32, *mut usize, *mut *const GraphicsInfo) -> Status,
    pub set: extern "efiapi" fn(*mut Graphics, u32) -> Status,
    #[expect(clippy::type_complexity)]
    pub copy: extern "efiapi" fn(*mut Graphics, *const u32, u32, usize, usize, usize, usize, usize, usize, usize) -> Status,
    pub mode: *const GraphicsMode,
}
/// `Graphics::copy` from memory to the screen.
pub const TO_SCREEN: u32 = 2;

static IMAGE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static TABLE: AtomicPtr<SystemTable> = AtomicPtr::new(null_mut());

/// Called once, by the first instructions of the program (start.rs).
pub fn remember(image: Handle, table: *mut SystemTable) {
    IMAGE.store(image, Relaxed);
    TABLE.store(table, Relaxed);
}

pub fn image() -> Handle {
    IMAGE.load(Relaxed)
}

pub fn table() -> &'static SystemTable {
    // SAFETY: `remember` ran before everything else, and the table stays as
    // long as the firmware's services do, which this program never ends.
    unsafe { &*TABLE.load(Relaxed) }
}

pub fn boot() -> &'static BootServices {
    // SAFETY: as in `table`.
    unsafe { &*table().boot }
}

/// Memory that is never given back; None if there is no such piece.
pub fn pages(bytes: usize) -> Option<*mut u8> {
    let mut at = 0u64;
    let status = (boot().allocate_pages)(0, PROGRAM_DATA, bytes.div_ceil(4096), &mut at);
    (status == 0).then_some(at as *mut u8)
}

/// The interface `guid` of `handle`, or of whoever has one.
pub fn find<T>(handle: Handle, guid: &Guid) -> Option<*mut T> {
    let mut at = null_mut();
    if !handle.is_null() && (boot().interface)(handle, guid, &mut at) == 0 && !at.is_null() {
        return Some(at.cast());
    }
    ((boot().locate)(guid, null_mut(), &mut at) == 0 && !at.is_null()).then_some(at.cast())
}

/// Bytes in the largest free piece of memory.
pub fn largest_free() -> usize {
    let mut map = vec![0u64; 8192];
    let (mut bytes, mut key, mut step, mut version) = (map.len() * 8, 0, 0, 0);
    let status = (boot().memory_map)(&mut bytes, map.as_mut_ptr().cast(), &mut key, &mut step, &mut version);
    if status != 0 || step < size_of::<MemoryRange>() {
        return 0;
    }
    (0..bytes / step)
        // SAFETY: the firmware wrote `bytes` bytes of ranges `step` apart.
        .map(|i| unsafe { map.as_ptr().cast::<u8>().add(i * step).cast::<MemoryRange>().read() })
        .filter(|r| r.kind == FREE_MEMORY)
        .map(|r| r.pages as usize * 4096)
        .max()
        .unwrap_or(0)
}

/// Waits for a key.
pub fn key() -> Key {
    let input = table().input;
    let mut key = Key::default();
    // SAFETY: the firmware's own object, used from its one thread.
    unsafe {
        while ((*input).read)(input, &mut key) != 0 {
            let mut which = 0;
            if (boot().wait)(1, &(*input).wait, &mut which) != 0 {
                (boot().stall)(10_000);
            }
        }
    }
    key
}

/// Whether a key was hit; forgets it.
pub fn hit() -> bool {
    let input = table().input;
    // SAFETY: as in `key`.
    unsafe { ((*input).read)(input, &mut Key::default()) == 0 }
}

/// Forgets keys that were hit while nobody waited for one.
pub fn drop_keys() {
    while hit() {}
}

/// Text on the firmware's console.
pub fn print(text: &str) {
    let out = table().output;
    let mut wide: Vec<u16> = Vec::with_capacity(text.len() + 2);
    for c in text.encode_utf16() {
        if c == b'\n' as u16 {
            wide.push(b'\r' as u16);
        }
        wide.push(c);
    }
    wide.push(0);
    // SAFETY: as in `key`, and the text ends with a zero.
    unsafe { ((*out).print)(out, wide.as_ptr()) };
}

pub fn switch_off() -> ! {
    // SAFETY: as in `table`.
    unsafe { ((*table().runtime).reset)(2, 0, 0, null_mut()) }
}

pub fn restart() -> ! {
    // SAFETY: as in `table`.
    unsafe { ((*table().runtime).reset)(0, 0, 0, null_mut()) }
}
