//! A second network, for every second helper thread (`cfg(helper)`, build.rs).
//!
//! All threads share one hash table, and what one finds the others read there. Two
//! networks err in different places, so threads that do not all ask the same one
//! find more between them, and since a thread evaluates for itself anyway, that
//! costs no work, only memory. (Like idea: Triumviratus.) One thread has no use for
//! it: then it is not in memory, and the program does all as if it were not there.
//!
//! It is built in like the first, in a file of its own. A first network from
//! elsewhere (`EvalFile`) does not get the built-in second one for a partner, whose
//! score may mean something else; then the helpers ask the first, or the file that
//! `HelperFile` names.

use super::*;

#[cfg(embedded_helper)]
static EMBEDDED: &[u8] = include_bytes!(env!("MORUMORI_HELPER_NET"));

/// As for the first: a file that is cut off ends the build, not the play.
#[cfg(embedded_helper)]
const _: () = if let Some((_, threats, pairs)) = BUNDLED { whole(PARTNER.0, threats, pairs, PARTNER.1) };

/// What `HelperFile` is before anybody sets it.
pub const DEFAULT: &str = if cfg!(embedded_helper) { "<built-in>" } else { "<none>" };

static SECOND: AtomicPtr<Network> = AtomicPtr::new(std::ptr::null_mut());

#[cfg(not(test))]
static FIRST_IS_BUILT_IN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
thread_local! {
    /// The helpers' own network for the test on this thread alone.
    pub static TEST_SECOND: std::cell::Cell<Option<&'static Network>> = const { std::cell::Cell::new(None) };
    static FIRST_IS_BUILT_IN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The helpers' own network, if there is one.
pub fn second() -> Option<&'static Network> {
    #[cfg(test)]
    return TEST_SECOND.get();
    #[cfg(not(test))]
    unsafe {
        SECOND.load(Relaxed).as_ref()
    }
}

/// Said with every change of the first network.
pub(super) fn first_is_built_in(yes: bool) {
    #[cfg(not(test))]
    FIRST_IS_BUILT_IN.store(yes, Relaxed);
    #[cfg(test)]
    FIRST_IS_BUILT_IN.set(yes);
}

/// The network of these bytes, in memory of its own.
fn made(bytes: &[u8]) -> Result<*mut Network, String> {
    let net = place();
    if net.is_null() {
        return Err("no memory for a second network".into());
    }
    // SAFETY: that memory.
    unsafe { filled(net, bytes) }
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Choice {
    None,
    BuiltIn,
    File(String),
}

/// Which second network an engine is to have, and which it has. Only one engine of
/// a process has helpers.
#[derive(Debug)]
pub struct Helpers {
    wanted: Choice,
    held: Choice,
    /// The file has been named again: it may be another by now.
    again: bool,
}

impl Default for Helpers {
    fn default() -> Helpers {
        Helpers { wanted: Choice::BuiltIn, held: Choice::None, again: false }
    }
}

impl Helpers {
    /// The option `HelperFile`. What is no network at first sight is said at once;
    /// the whole file is read when there are helpers. One thread has no use for it
    /// and pays for its first bytes only.
    pub fn name(&mut self, value: &str) -> Result<(), String> {
        self.wanted = match value {
            "" | "<built-in>" => Choice::BuiltIn,
            "<none>" | "<empty>" => Choice::None,
            path => Choice::File(path.to_string()),
        };
        self.again = matches!(self.wanted, Choice::File(_));
        if let Choice::File(path) = &self.wanted {
            use std::io::Read;
            let mut front = Vec::new();
            let read = std::fs::File::open(path).and_then(|file| file.take(HEADER as u64).read_to_end(&mut front));
            let checked = read.map_err(|e| format!("cannot read {path}: {e}")).and_then(|_| begins_right(&front));
            return checked.inspect_err(|_| self.wanted = Choice::None);
        }
        Ok(())
    }

    /// What so many threads ask beside the first network.
    fn choice(&self, threads: usize) -> Choice {
        #[cfg(not(test))]
        let built_in = FIRST_IS_BUILT_IN.load(Relaxed);
        #[cfg(test)]
        let built_in = FIRST_IS_BUILT_IN.get();
        match &self.wanted {
            _ if threads < 2 => Choice::None,
            Choice::BuiltIn if !cfg!(embedded_helper) || !built_in => Choice::None,
            choice => choice.clone(),
        }
    }

    /// Whether `fit` would change nothing.
    pub fn fits(&self, threads: usize) -> bool {
        self.choice(threads) == self.held && !(self.again && threads > 1)
    }

    /// Whether every second helper has a network of its own.
    pub fn held(&self) -> bool {
        self.held != Choice::None
    }

    /// Bring the second network that so many threads ask into memory, or give it
    /// back. If that fails, all threads ask the first, until another is named.
    ///
    /// # Safety
    /// Nothing uses the one before any more: no worker and no copy of it is left.
    pub unsafe fn fit(&mut self, threads: usize) -> Result<(), String> {
        if self.fits(threads) {
            return Ok(());
        }
        let choice = self.choice(threads);
        self.held = Choice::None;
        let old = SECOND.swap(std::ptr::null_mut(), Relaxed);
        if !old.is_null() {
            // SAFETY: made by `made`, with this layout.
            unsafe { crate::tt::free(old.cast(), room()) };
        }
        let net = match &choice {
            Choice::None => return Ok(()),
            #[cfg(embedded_helper)]
            Choice::BuiltIn => made(EMBEDDED),
            #[cfg(not(embedded_helper))]
            Choice::BuiltIn => unreachable!(),
            Choice::File(path) => std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}")).and_then(|file| made(&file)),
        };
        self.again = false;
        SECOND.store(net.inspect_err(|_| self.wanted = Choice::None)?, Relaxed);
        self.held = choice;
        Ok(())
    }
}

#[cfg(all(test, embedded_helper))]
mod tests {
    use super::*;

    /// The one test that has such a network of the process: it is there with the
    /// second thread and beside the built-in first alone, it says what its file says,
    /// and what cannot be read leaves none.
    #[test]
    fn the_partner_comes_with_the_second_thread() {
        crate::tests::init();
        let there = || unsafe { SECOND.load(Relaxed).as_ref() };
        let boards = ["rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", "4k3/p1p5/8/3r4/8/2N5/PP6/4K2R w K - 0 1", "3qk3/pp6/8/8/8/8/PP6/3QK3 b - - 0 1"]
            .map(|fen| Position::from_fen(fen).unwrap());
        let says = |net: &Network| boards.map(|pos| evaluate_fresh(net, &pos));
        // SAFETY: nobody searches with it.
        let fit = |helpers: &mut Helpers, threads| unsafe { helpers.fit(threads) };
        let expected = says(unsafe { &*made(EMBEDDED).unwrap() });
        assert_ne!(expected, says(bundled_for_tests()));

        let mut helpers = Helpers::default();
        for (built_in, threads, some) in [(true, 1, false), (true, 4, true), (true, 2, true), (true, 1, false), (true, 2, true), (false, 2, false), (true, 32, true), (true, 1, false)] {
            first_is_built_in(built_in);
            fit(&mut helpers, threads).unwrap();
            assert!(helpers.fits(threads) && helpers.held() == some && there().is_some() == some, "{built_in} {threads}");
            assert!(there().is_none_or(|net| says(net) == expected));
        }
        // From a file, cut off in the middle, and good again; without helpers unread.
        let path = std::env::temp_dir().join(format!("MoruMori-1-partner-{}.nnue", std::process::id()));
        let name = path.to_str().unwrap();
        std::fs::write(&path, &EMBEDDED[..EMBEDDED.len() / 2]).unwrap();
        helpers.name(name).unwrap();
        fit(&mut helpers, 1).unwrap();
        assert!(fit(&mut helpers, 4).is_err() && there().is_none() && helpers.fits(4));
        std::fs::write(&path, EMBEDDED).unwrap();
        helpers.name(name).unwrap();
        assert!(!helpers.fits(4) && helpers.fits(1));
        first_is_built_in(false);
        fit(&mut helpers, 4).unwrap();
        assert_eq!(says(there().unwrap()), expected);
        std::fs::remove_file(&path).unwrap();
        assert!(helpers.name(name).is_err());
        fit(&mut helpers, 4).unwrap();
        assert!(there().is_none());
        helpers.name("<built-in>").unwrap();
        assert!(helpers.fits(4));
        first_is_built_in(true);
        fit(&mut helpers, 4).unwrap();
        assert!(there().is_some());
        helpers.name("<none>").unwrap();
        fit(&mut helpers, 4).unwrap();
        assert!(there().is_none());
    }
}
