//! Machines with more than one memory: which processors each of them belongs
//! to, and how the threads of a search spread over them.
//!
//! A server with several processors reaches the memory of its neighbours
//! slowly. So a search that needs more threads than one of them has cores gives
//! every thread a place, where its own tables and a copy of the network lie,
//! and spreads the hash table over all. A smaller search, and any search on a
//! machine with one memory, is left to the operating system; so is every
//! step the system refuses.

use std::path::Path;
use std::sync::OnceLock;

/// The processors that share a memory. Linux: a NUMA node, less what the
/// process may not use (`taskset`, `numactl`, containers). Windows: a node
/// or the rest of a processor group, which no thread leaves by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    /// The number of the node (Linux) or the processor group (Windows).
    id: usize,
    cpus: Vec<usize>,
    /// How many cores these processors are: two threads on one core are little
    /// more than one. (Windows: not asked, as many as processors.)
    cores: usize,
}

/// The places of this machine, asked for once.
fn places() -> &'static [Place] {
    static PLACES: OnceLock<Vec<Place>> = OnceLock::new();
    PLACES.get_or_init(os::places)
}

/// Where the threads of a search belong.
#[derive(Clone, Debug)]
pub struct Crew {
    threads: usize,
    /// Empty if the threads are left to the operating system.
    places: Vec<Place>,
}

impl Crew {
    pub fn new(threads: usize) -> Crew {
        // Without threads there may still be cores to search with (boot/).
        Crew::on(if threads == 1 || cfg!(single) { &[] } else { places() }, threads)
    }

    fn on(places: &[Place], threads: usize) -> Crew {
        let largest = places.iter().map(|p| p.cores).max().unwrap_or(0);
        let spread = places.len() > 1 && threads > largest;
        Crew { threads, places: if spread { places.to_vec() } else { Vec::new() } }
    }

    pub fn threads(&self) -> usize {
        self.threads
    }

    /// How many places the threads are spread over (0: they have none).
    pub fn places(&self) -> usize {
        self.places.len()
    }

    /// The place of a thread: neighbours stay together, and every place gets
    /// its share of the threads by the number of its processors.
    pub fn place(&self, thread: usize) -> usize {
        let cpus: usize = self.places.iter().map(|p| p.cpus.len()).sum();
        let mut cpu = thread % self.threads * cpus / self.threads;
        for (i, place) in self.places.iter().enumerate() {
            if cpu < place.cpus.len() {
                return i;
            }
            cpu -= place.cpus.len();
        }
        0
    }

    /// Keep the calling thread, which does the work of `thread`, at its place.
    /// It may move between the processors there.
    pub fn settle(&self, thread: usize) {
        if !self.places.is_empty() {
            os::stay(&self.places[self.place(thread)]);
        }
    }

    /// Run `work(0..parts)`, each part on a thread of its own, all at the same
    /// time and spread like the search. A part the system has no thread for
    /// is done here, as are all where there are no threads.
    pub fn share(&self, parts: usize, work: impl Fn(usize) + Sync) {
        if cfg!(single) {
            return (0..parts).for_each(work);
        }
        // Without places the calling thread can take a part itself.
        let own = self.places.is_empty() as usize;
        std::thread::scope(|scope| {
            let work = &work;
            for part in own..parts {
                let thread = part * self.threads / parts;
                let started = std::thread::Builder::new().spawn_scoped(scope, move || {
                    self.settle(thread);
                    work(part);
                });
                if started.is_err() {
                    work(part);
                }
            }
            if own == 1 && parts > 0 {
                work(0);
            }
        });
    }

    /// Have the pages of this memory, not touched yet, come from all places in
    /// turn. If the system has no such order they come from the place of the
    /// thread that touches them first.
    pub fn interleave(&self, memory: *mut u8, bytes: usize) {
        if !self.places.is_empty() {
            os::interleave(&self.places, memory, bytes);
        }
    }
}

/// "0-3,8,10-11", the way Linux writes sets of processors and nodes.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn parse_list(text: &str) -> Vec<usize> {
    let mut all = Vec::new();
    for part in text.trim().split(',') {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        if let (Ok(first), Ok(last)) = (first.parse::<usize>(), last.parse::<usize>()) {
            all.extend(first..=last.min(first + 0xFFFF));
        }
    }
    all
}

/// The nodes Linux describes in `root` (/sys/devices/system/node), with those
/// of their processors that are `allowed`.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn read_nodes(root: &Path, allowed: impl Fn(usize) -> bool) -> Vec<Place> {
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap_or_default();
    parse_list(&read("online"))
        .into_iter()
        .map(|id| {
            let cpus: Vec<usize> =
                parse_list(&read(&format!("node{id}/cpulist"))).into_iter().filter(|&cpu| allowed(cpu)).collect();
            // A core is known by the first of its processors.
            let first = |&cpu: &usize| {
                let core = parse_list(&read(&format!("node{id}/cpu{cpu}/topology/thread_siblings_list")));
                core.first().copied().unwrap_or(cpu)
            };
            let cores = cpus.iter().map(first).collect::<std::collections::HashSet<_>>().len();
            Place { id, cpus, cores }
        })
        // Some machines have memory without processors.
        .filter(|place| !place.cpus.is_empty())
        .collect()
}

#[cfg(target_os = "linux")]
mod os {
    use super::{Path, Place, read_nodes};
    use core::ffi::{c_int, c_ulong};

    /// Room for 8,192 processors.
    type CpuSet = [c_ulong; 8192 / c_ulong::BITS as usize];
    const NONE: CpuSet = [0; 8192 / c_ulong::BITS as usize];

    unsafe extern "C" {
        fn sched_getaffinity(thread: c_int, size: usize, set: *mut CpuSet) -> c_int;
        fn sched_setaffinity(thread: c_int, size: usize, set: *const CpuSet) -> c_int;
    }

    pub fn places() -> Vec<Place> {
        let mut own = NONE;
        // SAFETY: the set has the size it is said to have; 0 is this thread.
        if unsafe { sched_getaffinity(0, size_of::<CpuSet>(), &mut own) } != 0 {
            return Vec::new();
        }
        let bits = c_ulong::BITS as usize;
        read_nodes(Path::new("/sys/devices/system/node"), |cpu| {
            own.get(cpu / bits).is_some_and(|word| word >> (cpu % bits) & 1 != 0)
        })
    }

    pub fn stay(place: &Place) {
        let mut set = NONE;
        let bits = c_ulong::BITS as usize;
        for &cpu in &place.cpus {
            if let Some(word) = set.get_mut(cpu / bits) {
                *word |= 1 << (cpu % bits);
            }
        }
        // SAFETY: as above. A refusal leaves the thread where it was.
        unsafe { sched_setaffinity(0, size_of::<CpuSet>(), &set) };
    }

    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    pub fn interleave(places: &[Place], memory: *mut u8, bytes: usize) {
        use core::ffi::c_long;
        unsafe extern "C" {
            fn syscall(number: c_long, ...) -> c_long;
        }
        const MBIND: c_long = if cfg!(target_arch = "x86_64") { 237 } else { 235 };
        const MPOL_INTERLEAVE: c_long = 3;
        let mut nodes = [0u64; 16];
        for place in places {
            if let Some(word) = nodes.get_mut(place.id / 64) {
                *word |= 1 << (place.id % 64);
            }
        }
        // SAFETY: the memory is ours, and where its pages lie changes nothing
        // that they hold. The kernel reads one bit less than it is told.
        unsafe {
            syscall(MBIND, memory, bytes, MPOL_INTERLEAVE, nodes.as_ptr(), nodes.len() as c_long * 64 + 1, 0 as c_long);
        }
    }

    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    pub fn interleave(_: &[Place], _: *mut u8, _: usize) {}
}

#[cfg(windows)]
mod os {
    use super::Place;

    #[repr(C)]
    #[derive(Default)]
    struct GroupAffinity {
        mask: usize,
        group: u16,
        reserved: [u16; 3],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetActiveProcessorGroupCount() -> u16;
        fn GetActiveProcessorCount(group: u16) -> u32;
        fn GetNumaHighestNodeNumber(highest: *mut u32) -> i32;
        fn GetNumaNodeProcessorMaskEx(node: u16, mask: *mut GroupAffinity) -> i32;
        fn GetCurrentProcess() -> isize;
        fn GetProcessAffinityMask(process: isize, own: *mut usize, system: *mut usize) -> i32;
        fn GetCurrentThread() -> isize;
        fn SetThreadGroupAffinity(thread: isize, to: *const GroupAffinity, from: *mut GroupAffinity) -> i32;
    }

    pub fn places() -> Vec<Place> {
        let mut found: Vec<GroupAffinity> = Vec::new();
        // SAFETY: plain questions, answered into variables of the right type.
        unsafe {
            let mut highest = 0;
            if GetNumaHighestNodeNumber(&mut highest) == 0 {
                return Vec::new();
            }
            for node in 0..=highest.min(1023) as u16 {
                let mut mask = GroupAffinity::default();
                if GetNumaNodeProcessorMaskEx(node, &mut mask) != 0 && mask.mask != 0 {
                    found.push(mask);
                }
            }
            // A node of more than 64 processors names only those of its first
            // group: the others make a place of their own.
            for group in 0..GetActiveProcessorGroupCount() {
                let all = usize::MAX >> (usize::BITS - GetActiveProcessorCount(group).clamp(1, usize::BITS));
                let named = found.iter().filter(|m| m.group == group).fold(0, |sum, m| sum | m.mask);
                if all & !named != 0 {
                    found.push(GroupAffinity { mask: all & !named, group, reserved: [0; 3] });
                }
            }
            // Within one group the process may have been kept to some of its
            // processors; with more than one the answer is 0.
            let (mut own, mut system) = (0, 0);
            if GetProcessAffinityMask(GetCurrentProcess(), &mut own, &mut system) != 0 && own != 0 {
                found.iter_mut().for_each(|m| m.mask &= own);
            }
        }
        found
            .iter()
            .filter(|m| m.mask != 0)
            .map(|m| Place {
                id: m.group as usize,
                cpus: (0..usize::BITS as usize).filter(|cpu| m.mask >> cpu & 1 != 0).collect(),
                cores: m.mask.count_ones() as usize,
            })
            .collect()
    }

    pub fn stay(place: &Place) {
        let to = GroupAffinity {
            mask: place.cpus.iter().fold(0, |mask, cpu| mask | 1 << cpu),
            group: place.id as u16,
            reserved: [0; 3],
        };
        // SAFETY: `to` is what the call reads, and it may be told not to say
        // what was before. A refusal leaves the thread where it was.
        unsafe { SetThreadGroupAffinity(GetCurrentThread(), &to, std::ptr::null_mut()) };
    }

    pub fn interleave(_: &[Place], _: *mut u8, _: usize) {}
}

#[cfg(not(any(target_os = "linux", windows)))]
mod os {
    use super::Place;

    pub fn places() -> Vec<Place> {
        Vec::new()
    }

    pub fn stay(_: &Place) {}

    pub fn interleave(_: &[Place], _: *mut u8, _: usize) {}
}

/// A crew on a machine that does not exist, for tests: `threads` threads on
/// places with so many processors each.
#[cfg(test)]
pub fn imagined(cpus: &[usize], threads: usize) -> Crew {
    let mut first = 0;
    let places: Vec<Place> = cpus
        .iter()
        .enumerate()
        .map(|(id, &n)| {
            first += n;
            Place { id, cpus: (first - n..first).collect(), cores: n }
        })
        .collect();
    Crew::on(&places, threads)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    #[test]
    fn lists_of_processors() {
        assert_eq!(parse_list("0-3,8,10-11\n"), [0, 1, 2, 3, 8, 10, 11]);
        assert_eq!(parse_list("0\n"), [0]);
        assert_eq!(parse_list(""), []);
        assert_eq!(parse_list("x,3-,5"), [5]);
    }

    /// Two nodes with processors, their threads numbered as usual after all
    /// cores, and one node of memory alone.
    #[test]
    fn nodes_as_linux_tells_them() {
        let root = std::env::temp_dir().join(format!("morumori-nodes-{}", std::process::id()));
        for (name, text) in [
            ("online", "0-2"),
            ("node0/cpulist", "0-1,4-5\n"),
            ("node1/cpulist", "2-3,6-7\n"),
            ("node2/cpulist", "\n"),
            ("node1/cpu2/topology/thread_siblings_list", "2,6\n"),
            ("node1/cpu3/topology/thread_siblings_list", "3,7\n"),
            ("node1/cpu6/topology/thread_siblings_list", "2,6\n"),
            ("node1/cpu7/topology/thread_siblings_list", "3,7\n"),
        ] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let all = read_nodes(&root, |_| true);
        // Of the first node's cores nothing is told: every processor is one.
        let [zero, one] = [(0, vec![0, 1, 4, 5], 4), (1, vec![2, 3, 6, 7], 2)].map(|(id, cpus, cores)| Place { id, cpus, cores });
        assert_eq!(all, [zero, one]);
        // Kept to four processors of the second node, there is one place.
        assert_eq!(read_nodes(&root, |cpu| cpu & 2 != 0), all[1..]);
        assert_eq!(read_nodes(&root.join("nothing"), |_| true), []);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn threads_are_spread_by_processors() {
        // What fits one place is left alone.
        assert_eq!(imagined(&[64, 64], 64).places(), 0);
        assert_eq!(imagined(&[128], 512).places(), 0);
        for (cpus, threads) in [(vec![64, 64], 65), (vec![96, 96], 192), (vec![4; 8], 512), (vec![16, 48, 8], 60)] {
            let crew = imagined(&cpus, threads);
            assert_eq!(crew.places(), cpus.len());
            let at: Vec<usize> = (0..threads).map(|t| crew.place(t)).collect();
            assert!(at.is_sorted());
            for (place, &n) in cpus.iter().enumerate() {
                let share = (n * threads) as f64 / cpus.iter().sum::<usize>() as f64;
                let got = at.iter().filter(|&&p| p == place).count() as f64;
                assert!((got - share).abs() <= 1.0, "{cpus:?} {threads}: {got} at {place}");
            }
        }
    }

    /// Every part once, whether or not the processors exist.
    #[test]
    fn all_parts_are_done() {
        assert_eq!(Crew::new(8).threads(), 8);
        for crew in [Crew::new(1), Crew::new(8), imagined(&[2, 2], 8)] {
            for parts in [0, 1, 7, 2000] {
                let done: Vec<AtomicUsize> = (0..parts).map(|_| AtomicUsize::new(0)).collect();
                crew.share(parts, |i| {
                    done[i].fetch_add(1, Relaxed);
                });
                assert!(done.iter().all(|d| d.load(Relaxed) == 1));
            }
        }
    }
}
