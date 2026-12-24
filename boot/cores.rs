//! The search on all processor cores. There are no threads here, but the
//! firmware of an x86-64 computer can start a function on the other cores
//! (its "MP services"). Such a core may not use the firmware, nor memory
//! that is not there yet, and gets a stack of a few kilobytes; a helper's
//! part of the search needs neither of the first two, and the stack is ours.
//!
//! The compiler believes in one core on this target and makes ordinary loads
//! and stores of atomic ones. That is what the search asks for on this
//! processor; the one place that needs more is written out (`TICKET`).

use super::efi;
use crate::position::Position;
use crate::search::{Limits, SearchResult, Worker};
use std::arch::{asm, global_asm};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::*};

const STACK: usize = 4 << 20;
/// More cores than anybody has at home; every helper takes 10 MB.
const MOST: usize = 64;

#[repr(C)]
struct Services {
    count: extern "efiapi" fn(*mut Services, *mut usize, *mut usize) -> efi::Status,
    info: usize,
    start_all: extern "efiapi" fn(
        *mut Services,
        unsafe extern "efiapi" fn(*mut c_void),
        bool,
        efi::Handle,
        usize,
        *mut c_void,
        *mut *mut usize,
    ) -> efi::Status,
}

/// What the helpers find when they arrive.
struct Task {
    workers: *mut Worker,
    pos: *const Position,
}
static TASK: AtomicPtr<Task> = AtomicPtr::new(null_mut());
/// How many helpers it is for; a core that comes too late finds its place
/// taken and leaves the task alone.
static PLACES: AtomicU32 = AtomicU32::new(0);
/// The next one to come takes this number.
static TICKET: AtomicU32 = AtomicU32::new(0);
/// Ends of the helpers' stacks.
static STACKS: [AtomicPtr<u8>; MOST] = [const { AtomicPtr::new(null_mut()) }; MOST];
static DONE: [AtomicBool; MOST] = [const { AtomicBool::new(true) }; MOST];
/// Signalled some time after all cores have come back to the firmware, which
/// takes no new work before. Null while none is out.
static BACK: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

// A core arrives: number, wide registers on, own stack, `help`.
global_asm!(
    "morumori_core:",
    "push rbx",
    "push rsi",
    "mov esi, 1",
    "lock xadd dword ptr [rip + {ticket}], esi",
    "cmp esi, {most}",
    "jae 3f",
    "mov eax, 1",
    "xor ecx, ecx",
    "cpuid",
    "mov rax, cr0",
    "and eax, 0xfffffff3",
    "or eax, 2",
    "mov cr0, rax",
    "mov rax, cr4",
    "or eax, 0x600",
    "mov cr4, rax",
    "and ecx, 0x14000000",
    "cmp ecx, 0x14000000",
    "jne 2f",
    "or eax, 0x40000",
    "mov cr4, rax",
    "xor ecx, ecx",
    "xgetbv",
    "or eax, 7",
    "xsetbv",
    "2:",
    "lea rax, [rip + {stacks}]",
    "mov rax, [rax + 8 * rsi]",
    "test rax, rax",
    "jz 3f",
    "mov rbx, rsp",
    "lea rsp, [rax - 48]",
    "mov dword ptr [rsp + 32], 0x1f80",
    "ldmxcsr [rsp + 32]",
    "mov ecx, esi",
    "call {help}",
    "mov rsp, rbx",
    "3:",
    "pop rsi",
    "pop rbx",
    "ret",
    ticket = sym TICKET,
    most = const MOST,
    stacks = sym STACKS,
    help = sym help,
);
unsafe extern "efiapi" {
    fn morumori_core(unused: *mut c_void);
}

/// On another core, on its own stack: the search of one helper.
extern "efiapi" fn help(number: usize) {
    if number >= PLACES.load(Relaxed) as usize {
        return;
    }
    // SAFETY: `go` leaves the task and the workers alone until every place
    // is `DONE`, and no two cores have one number.
    unsafe {
        let task = &*TASK.load(Acquire);
        (*task.workers.add(number)).iterate(&*task.pos, &Limits { silent: true, ..Limits::default() });
    }
    DONE[number].store(true, Release);
}

fn services() -> Option<*mut Services> {
    efi::find(null_mut(), &efi::PROCESSORS)
}

/// How many cores can search, this one included. Makes the helpers' stacks.
pub fn count() -> usize {
    let Some(services) = services() else { return 1 };
    let (mut all, mut ready) = (0, 0);
    // SAFETY: the firmware's own object, used from the core that may.
    if unsafe { ((*services).count)(services, &mut all, &mut ready) } != 0 {
        return 1;
    }
    let mut cores = 1;
    for stack in STACKS.iter().take(ready.saturating_sub(1)) {
        if stack.load(Relaxed).is_null() {
            let Some(bottom) = efi::pages(STACK) else { break };
            stack.store(bottom.wrapping_add(STACK), Relaxed);
        }
        cores += 1;
    }
    cores
}

/// Takes the places of cores that never came and waits for the others.
fn collect(places: usize) {
    loop {
        let mut number = 1u32;
        // SAFETY: an addition that no other core can come between.
        unsafe { asm!("lock xadd dword ptr [{}], {:e}", in(reg) &TICKET, inout(reg) number, options(nostack)) };
        if number as usize >= places {
            break;
        }
        DONE[number as usize].store(true, Relaxed);
    }
    while !DONE[..places].iter().all(|d| d.load(Acquire)) {
        std::hint::spin_loop();
    }
}

/// Sends the other cores to work on `task`; false if they stay at home.
fn send(task: &mut Task, places: usize) -> bool {
    let Some(services) = services() else { return false };
    let back = BACK.swap(null_mut(), Relaxed);
    let mut event = back;
    if event.is_null() {
        if (efi::boot().create_event)(0, 0, null_mut(), null_mut(), &mut event) != 0 {
            return false;
        }
    } else {
        (efi::boot().wait)(1, &event, &mut 0);
    }
    PLACES.store(places as u32, Relaxed);
    TICKET.store(0, Relaxed);
    for done in &DONE[..places] {
        done.store(false, Relaxed);
    }
    TASK.store(task, Release);
    // SAFETY: as in `count`; `morumori_core` is made to be started so.
    let status = unsafe { ((*services).start_all)(services, morumori_core, false, event, 0, null_mut(), null_mut()) };
    if status == 0 {
        BACK.store(event, Relaxed);
    }
    status == 0
}

/// Before the program ends: the cores are the firmware's again.
pub fn leave() {
    let event = BACK.swap(null_mut(), Relaxed);
    if !event.is_null() {
        (efi::boot().wait)(1, &event, &mut 0);
    }
}

/// Shorter searches are not worth the way: the firmware takes the cores back
/// at its leisure, about a tenth of a second.
const WORTH_MS: u64 = 500;

/// `search::go` with a core for every worker.
pub fn go(workers: &mut [Worker], pos: &Position, limits: &Limits, answer: impl FnOnce(&SearchResult)) -> SearchResult {
    let sh = workers[0].sh.clone();
    sh.tt.new_search();
    for n in &sh.nodes {
        n.store(0, Relaxed);
    }
    let (main, helpers) = workers.split_first_mut().unwrap();
    let places = if limits.movetime.is_some_and(|ms| ms >= WORTH_MS) { helpers.len() } else { 0 };
    for h in helpers.iter_mut() {
        h.keys.clone_from(&main.keys);
        // Room for the longest line, as a helper cannot ask for more.
        h.keys.reserve(1024);
    }
    let mut task = Task { workers: helpers.as_mut_ptr(), pos };
    let sent = places > 0 && send(&mut task, places);
    let result = main.iterate(pos, limits);
    sh.stop.store(true, Relaxed);
    if sent {
        collect(places);
    }
    let result = SearchResult { nodes: sh.total_nodes(), ..result };
    answer(&result);
    result
}
