/* SPDX-License-Identifier: Apache-2.0 */

//! The few functions of the driver (`libcuda`) that are needed. The driver is opened when the program runs, so the program
//! also starts on computers without one. Names and numbers are those of NVIDIA's documentation of the CUDA driver API.

use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

#[cfg(unix)]
mod library {
    use super::*;
    unsafe extern "C" {
        fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    pub fn open() -> *mut c_void {
        /* 2: RTLD_NOW */
        [c"libcuda.so.1", c"libcuda.so"]
            .iter()
            .map(|name| unsafe { dlopen(name.as_ptr(), 2) })
            .find(|l| !l.is_null())
            .unwrap_or(std::ptr::null_mut())
    }
    pub fn find(library: *mut c_void, name: &CStr) -> *mut c_void {
        unsafe { dlsym(library, name.as_ptr()) }
    }
}

#[cfg(windows)]
mod library {
    use super::*;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExA(name: *const c_char, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    pub fn open() -> *mut c_void {
        /* 0x800: only from the folder of Windows */
        unsafe { LoadLibraryExA(c"nvcuda.dll".as_ptr(), std::ptr::null_mut(), 0x800) }
    }
    pub fn find(library: *mut c_void, name: &CStr) -> *mut c_void {
        unsafe { GetProcAddress(library, name.as_ptr()) }
    }
}

pub type Address = u64;
type Handle = *mut c_void;

macro_rules! functions {
    ($($name:ident = $symbol:literal ($($t:ty),*);)+) => {
        struct Functions { $($name: unsafe extern "system" fn($($t),*) -> c_int,)+ }
        /* Functions of a library that stays open. */
        fn functions() -> Option<&'static Functions> {
            static ALL: OnceLock<Option<Functions>> = OnceLock::new();
            ALL.get_or_init(|| {
                let library = library::open();
                if library.is_null() {
                    return None;
                }
                Some(Functions { $($name: {
                    let function = library::find(library, $symbol);
                    if function.is_null() {
                        return None;
                    }
                    unsafe { std::mem::transmute::<*mut c_void, unsafe extern "system" fn($($t),*) -> c_int>(function) }
                },)+ })
            }).as_ref()
        }
    };
}
functions! {
    init = c"cuInit" (c_uint);
    device_count = c"cuDeviceGetCount" (*mut c_int);
    device = c"cuDeviceGet" (*mut c_int, c_int);
    device_name = c"cuDeviceGetName" (*mut c_char, c_int, c_int);
    device_attribute = c"cuDeviceGetAttribute" (*mut c_int, c_int, c_int);
    context_flags = c"cuDevicePrimaryCtxSetFlags_v2" (c_int, c_uint);
    context_retain = c"cuDevicePrimaryCtxRetain" (*mut Handle, c_int);
    context_release = c"cuDevicePrimaryCtxRelease_v2" (c_int);
    context_use = c"cuCtxSetCurrent" (Handle);
    driver_version = c"cuDriverGetVersion" (*mut c_int);
    link_create = c"cuLinkCreate_v2" (c_uint, *mut c_int, *mut *mut c_void, *mut Handle);
    link_add = c"cuLinkAddData_v2" (Handle, c_int, *mut c_void, usize, *const c_char, c_uint, *mut c_int, *mut *mut c_void);
    link_complete = c"cuLinkComplete" (Handle, *mut *mut c_void, *mut usize);
    link_destroy = c"cuLinkDestroy" (Handle);
    module_load = c"cuModuleLoadData" (*mut Handle, *const c_void);
    module_unload = c"cuModuleUnload" (Handle);
    module_function = c"cuModuleGetFunction" (*mut Handle, Handle, *const c_char);
    event_create = c"cuEventCreate" (*mut Handle, c_uint);
    event_destroy = c"cuEventDestroy_v2" (Handle);
    event_record = c"cuEventRecord" (Handle, Handle);
    event_wait = c"cuEventSynchronize" (Handle);
    event_time = c"cuEventElapsedTime" (*mut f32, Handle, Handle);
    line_create = c"cuStreamCreate" (*mut Handle, c_uint);
    line_destroy = c"cuStreamDestroy_v2" (Handle);
    line_wait = c"cuStreamWaitEvent" (Handle, Handle, c_uint);
    allocate = c"cuMemAlloc_v2" (*mut Address, usize);
    free = c"cuMemFree_v2" (Address);
    to_card = c"cuMemcpyHtoD_v2" (Address, *const c_void, usize);
    from_card = c"cuMemcpyDtoH_v2" (*mut c_void, Address, usize);
    launch = c"cuLaunchKernel" (Handle, c_uint, c_uint, c_uint, c_uint, c_uint, c_uint, c_uint, Handle, *mut *mut c_void, *mut *mut c_void);
}

pub type Result<T> = std::result::Result<T, String>;

fn check(what: &str, code: c_int) -> Result<()> {
    match code {
        0 => Ok(()),
        2 => Err(format!("{what}: the graphics card has no memory left")),
        code => Err(format!(
            "{what}: error {code} of the graphics card's driver"
        )),
    }
}

/// A card with the program on it.
pub struct Card {
    f: &'static Functions,
    device: c_int,
    context: Handle,
    module: Handle,
    /// Where work waits for its turn. Copies go beside it (in the driver's own line), so they do not wait for the work.
    line: Handle,
    /// Something was sent that may not have arrived yet.
    sent: AtomicBool,
    pub name: String,
}

/* The driver may be called by any thread that has set the context, which every function here does. */
unsafe impl Send for Card {}
unsafe impl Sync for Card {}

impl Card {
    /// The first card that can run the program (a `.ptx` text). `None`: there is no driver or no such card.
    ///
    /// The driver translates the program, which takes half a minute or more. In the folder `keep` the result stays for the
    /// next time.
    pub fn open(program: &str, keep: Option<&Path>) -> Option<Result<Card>> {
        let f = functions()?;
        unsafe {
            let (mut count, mut device) = (0, 0);
            if (f.init)(0) != 0 || (f.device_count)(&mut count) != 0 {
                return None;
            }
            /* 75: the first number of the "compute capability", 76: the second. */
            let able = |device| {
                let (mut major, mut minor) = (0, 0);
                (f.device_attribute)(&mut major, 75, device);
                (f.device_attribute)(&mut minor, 76, device);
                (major, minor) >= (7, 5)
            };
            (0..count).find(|i| (f.device)(&mut device, *i) == 0 && able(device))?;
            let mut name = [0 as c_char; 256];
            (f.device_name)(name.as_mut_ptr(), 255, device);
            let name = CStr::from_ptr(name.as_ptr()).to_string_lossy().into_owned();
            Some(Self::with(f, device, name, program, keep))
        }
    }

    unsafe fn with(
        f: &'static Functions,
        device: c_int,
        name: String,
        program: &str,
        keep: Option<&Path>,
    ) -> Result<Card> {
        unsafe {
            let mut context = std::ptr::null_mut();
            /* 4: a thread that waits for the card sleeps, for the processor has work, too. Without it, it is only slower. */
            (f.context_flags)(device, 4);
            check("opening the card", (f.context_retain)(&mut context, device))?;
            let mut card = Card {
                f,
                device,
                context,
                module: std::ptr::null_mut(),
                line: std::ptr::null_mut(),
                sent: AtomicBool::new(false),
                name,
            };
            card.enter()?;
            /* 1: it does not wait for the driver's own line, nor that for it. */
            check("opening the card", (f.line_create)(&mut card.line, 1))?;
            let kept = keep.map(|folder| {
                let (mut version, mut major, mut minor) = (0, 0, 0);
                (f.driver_version)(&mut version);
                (f.device_attribute)(&mut major, 75, device);
                (f.device_attribute)(&mut minor, 76, device);
                let program = crate::fingerprint(program.as_bytes());
                folder.join(format!("card-{program:016x}-{version}-{major}{minor}.bin"))
            });
            /* What was kept may be damaged: then it is made again. */
            if let Some(binary) = kept.as_ref().and_then(|path| std::fs::read(path).ok())
                && let Some(binary) = whole(&binary)
                && (f.module_load)(&mut card.module, binary.as_ptr().cast()) == 0
            {
                return Ok(card);
            }
            let binary = translate(f, program)?;
            check("loading the program", (f.module_load)(&mut card.module, binary.as_ptr().cast()))?;
            if let Some(path) = kept {
                /* Not being able to keep it only costs time. */
                let _ = store(&path, &binary);
            }
            Ok(card)
        }
    }

    fn enter(&self) -> Result<()> {
        check("using the card", unsafe {
            (self.f.context_use)(self.context)
        })
    }

    pub fn memory(self: &Arc<Self>, bytes: usize) -> Result<Memory> {
        self.enter()?;
        let mut address = 0;
        /* Nothing cannot be allocated, and an array without entries still wants an address. */
        check("memory", unsafe {
            (self.f.allocate)(&mut address, bytes.max(16))
        })?;
        Ok(Memory {
            card: self.clone(),
            address,
            bytes,
        })
    }

    /// Starts a function with `blocks` times `threads` threads, and waits until all are done.
    ///
    /// # Safety
    /// The function takes just these addresses, and reads and writes only what they hold.
    pub unsafe fn run(self: &Arc<Self>, function: &CStr, blocks: u32, threads: u32, arguments: &[u64]) -> Result<()> {
        unsafe { self.start(function, blocks, threads, arguments)?.wait().map(|_| ()) }
    }

    /// The same without waiting. What is started later begins when this is done.
    ///
    /// # Safety
    /// As for `run`, and nobody writes to the memory until it is done.
    pub unsafe fn start(
        self: &Arc<Self>,
        function: &CStr,
        blocks: u32,
        threads: u32,
        arguments: &[u64],
    ) -> Result<Started> {
        self.enter()?;
        unsafe {
            let mut handle = std::ptr::null_mut();
            check(
                "the program",
                (self.f.module_function)(&mut handle, self.module, function.as_ptr()),
            )?;
            let mut values = arguments.to_vec();
            let mut places: Vec<*mut c_void> = values
                .iter_mut()
                .map(|v| (v as *mut Address).cast())
                .collect();
            let none = std::ptr::null_mut();
            /* 0: with the time. The driver keeps an event for as long as somebody waits for it. */
            let event = |flags| -> Result<Event> {
                let mut event = Event { card: self.clone(), handle: none };
                check("starting", (self.f.event_create)(&mut event.handle, flags))?;
                Ok(event)
            };
            /* The driver may say that something is sent when it has only made a copy of it. */
            if self.sent.swap(false, Ordering::SeqCst) {
                let arrived = event(0)?;
                check("sending", (self.f.event_record)(arrived.handle, none))?;
                check("sending", (self.f.line_wait)(self.line, arrived.handle, 0))?;
            }
            /* 1: a thread that waits for it sleeps. */
            let (begin, end) = (event(0)?, event(1)?);
            check("starting", (self.f.event_record)(begin.handle, self.line))?;
            check(
                "starting",
                (self.f.launch)(
                    handle,
                    blocks,
                    1,
                    1,
                    threads,
                    1,
                    1,
                    0,
                    self.line,
                    places.as_mut_ptr(),
                    none.cast(),
                ),
            )?;
            check("starting", (self.f.event_record)(end.handle, self.line))?;
            Ok(Started { begin, end })
        }
    }
}

/// Translates the program for the card of the current context.
///
/// By the driver's linker, for that leaves the functions apart. If the program is loaded directly, the driver puts all of
/// them into one, which had not come to an end after 15 minutes and 30 GB of memory.
unsafe fn translate(f: &Functions, program: &str) -> Result<Vec<u8>> {
    let program = CString::new(program).map_err(|_| "the program for the card is damaged")?;
    let program = program.as_bytes_with_nul();
    /* 5 and 6: where the driver writes what is wrong, and how much room there is. */
    let mut log = vec![0u8; 8192];
    let mut options = [5, 6];
    let mut values = [log.as_mut_ptr().cast::<c_void>(), log.len() as *mut c_void];
    unsafe {
        let mut link = std::ptr::null_mut();
        check("the linker", (f.link_create)(2, options.as_mut_ptr(), values.as_mut_ptr(), &mut link))?;
        let (mut binary, mut size) = (std::ptr::null_mut(), 0);
        /* 1: PTX */
        let mut code = (f.link_add)(
            link,
            1,
            program.as_ptr().cast_mut().cast(),
            program.len(),
            c"kernel".as_ptr(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if code == 0 {
            code = (f.link_complete)(link, &mut binary, &mut size);
        }
        let result = if code == 0 {
            Ok(std::slice::from_raw_parts(binary.cast::<u8>(), size).to_vec())
        } else {
            let end = log.iter().position(|c| *c == 0).unwrap_or(0);
            let log = String::from_utf8_lossy(&log[..end]);
            Err(format!("the driver does not take the program: error {code} {log}"))
        };
        (f.link_destroy)(link);
        result
    }
}

/// A kept file ends with the fingerprint of what comes before.
fn whole(file: &[u8]) -> Option<&[u8]> {
    let (binary, end) = file.split_last_chunk::<8>()?;
    (crate::fingerprint(binary) == u64::from_le_bytes(*end)).then_some(binary)
}

fn store(path: &Path, binary: &[u8]) -> std::io::Result<()> {
    let mut file = binary.to_vec();
    file.extend(crate::fingerprint(binary).to_le_bytes());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    /* Another program may be reading or writing the same file. */
    let part = path.with_extension(format!("{}.part", std::process::id()));
    std::fs::write(&part, file)?;
    std::fs::rename(&part, path)
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe {
            (self.f.context_use)(self.context);
            if !self.module.is_null() {
                (self.f.module_unload)(self.module);
            }
            if !self.line.is_null() {
                (self.f.line_destroy)(self.line);
            }
            (self.f.context_release)(self.device);
        }
    }
}

/// A mark in the card's work.
struct Event {
    card: Arc<Card>,
    handle: Handle,
}

impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_null() && (self.card.f.context_use)(self.card.context) == 0 {
                (self.card.f.event_destroy)(self.handle);
            }
        }
    }
}

/// Work that the card has been given.
pub struct Started {
    begin: Event,
    end: Event,
}

impl Started {
    /// Waits until it is done, and says how many seconds the card took for it. That is not how long this thread waited:
    /// when the processor is busy, a thread may wake up long after.
    pub fn wait(&self) -> Result<f64> {
        let card = &self.end.card;
        card.enter()?;
        let mut time = 0.0;
        unsafe {
            check("computing", (card.f.event_wait)(self.end.handle))?;
            check("computing", (card.f.event_time)(&mut time, self.begin.handle, self.end.handle))?;
        }
        Ok(f64::from(time) * 1e-3)
    }
}

/// A piece of the card's memory.
pub struct Memory {
    card: Arc<Card>,
    pub address: Address,
    bytes: usize,
}

impl Memory {
    pub fn len(&self) -> usize {
        self.bytes
    }

    pub fn write(&self, bytes: &[u8]) -> Result<()> {
        assert!(bytes.len() <= self.bytes);
        self.card.enter()?;
        if bytes.is_empty() {
            return Ok(());
        }
        self.card.sent.store(true, Ordering::SeqCst);
        check("sending", unsafe {
            (self.card.f.to_card)(self.address, bytes.as_ptr().cast(), bytes.len())
        })
    }

    pub fn read(&self, bytes: &mut [u8]) -> Result<()> {
        assert!(bytes.len() <= self.bytes);
        self.card.enter()?;
        if bytes.is_empty() {
            return Ok(());
        }
        check("fetching", unsafe {
            (self.card.f.from_card)(bytes.as_mut_ptr().cast(), self.address, bytes.len())
        })
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        unsafe {
            if (self.card.f.context_use)(self.card.context) == 0 {
                (self.card.f.free)(self.address);
            }
        }
    }
}

/// A driver without a card. Its memory is that of the program, and its `render` adds the number of samples to every number of
/// the pixels, at once. So whatever is not added, or added twice, is seen. The steps of networks are done as the card does them.
#[cfg(test)]
pub(crate) mod pretended {
    use super::*;
    use crate::{Job, convolve};
    use std::sync::Mutex;
    use std::sync::atomic::AtomicI32;

    /// How many more starts go well, and how much memory is held.
    pub static STARTS: AtomicI32 = AtomicI32::new(i32::MAX);
    pub static HELD: Mutex<Vec<(Address, usize)>> = Mutex::new(Vec::new());
    static BINARY: [u8; 4] = [1, 2, 3, 4];

    /// The numbers above belong to one test at a time.
    pub fn alone() -> std::sync::MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    macro_rules! fine {
        ($($name:ident($($t:ty),*);)+) => { $(unsafe extern "system" fn $name($(_: $t),*) -> c_int { 0 })+ };
    }
    fine! {
        init(c_uint); device_name(*mut c_char, c_int, c_int); context_flags(c_int, c_uint); context_release(c_int);
        handle(Handle); two(Handle, Handle); line_wait(Handle, Handle, c_uint);
        link_add(Handle, c_int, *mut c_void, usize, *const c_char, c_uint, *mut c_int, *mut *mut c_void);
        module_load(*mut Handle, *const c_void);
        link_create(c_uint, *mut c_int, *mut *mut c_void, *mut Handle);
    }
    unsafe extern "system" fn number(out: *mut c_int) -> c_int {
        unsafe { *out = 1 };
        0
    }
    unsafe extern "system" fn device(out: *mut c_int, _: c_int) -> c_int {
        unsafe { number(out) }
    }
    unsafe extern "system" fn attribute(out: *mut c_int, which: c_int, _: c_int) -> c_int {
        unsafe { *out = if which == 75 { 8 } else { 6 } };
        0
    }
    unsafe extern "system" fn context(_: *mut Handle, _: c_int) -> c_int {
        0
    }
    unsafe extern "system" fn event_create(out: *mut Handle, _: c_uint) -> c_int {
        unsafe { *out = std::ptr::dangling_mut() };
        0
    }
    unsafe extern "system" fn link_complete(_: Handle, out: *mut *mut c_void, size: *mut usize) -> c_int {
        unsafe { (*out, *size) = (BINARY.as_ptr().cast_mut().cast(), BINARY.len()) };
        0
    }
    /// The function is its name.
    unsafe extern "system" fn module_function(out: *mut Handle, _: Handle, name: *const c_char) -> c_int {
        unsafe { *out = name.cast_mut().cast() };
        0
    }
    unsafe extern "system" fn event_time(out: *mut f32, _: Handle, _: Handle) -> c_int {
        unsafe { *out = 5.0 };
        0
    }
    unsafe extern "system" fn allocate(out: *mut Address, bytes: usize) -> c_int {
        let address = Box::leak(vec![0u128; bytes.div_ceil(16)].into_boxed_slice()).as_ptr() as Address;
        HELD.lock().unwrap().push((address, bytes));
        unsafe { *out = address };
        0
    }
    unsafe extern "system" fn free(address: Address) -> c_int {
        let mut held = HELD.lock().unwrap();
        let i = held.iter().position(|h| h.0 == address).unwrap();
        let (_, bytes) = held.swap_remove(i);
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(address as *mut u128, bytes.div_ceil(16))) });
        0
    }
    unsafe extern "system" fn to_card(to: Address, from: *const c_void, bytes: usize) -> c_int {
        unsafe { std::ptr::copy_nonoverlapping(from.cast::<u8>(), to as *mut u8, bytes) };
        0
    }
    unsafe extern "system" fn from_card(to: *mut c_void, from: Address, bytes: usize) -> c_int {
        unsafe { std::ptr::copy_nonoverlapping(from as *const u8, to.cast::<u8>(), bytes) };
        0
    }
    #[allow(clippy::too_many_arguments)]
    unsafe extern "system" fn launch(
        function: Handle,
        blocks: c_uint,
        _: c_uint,
        _: c_uint,
        threads: c_uint,
        _: c_uint,
        _: c_uint,
        _: c_uint,
        _: Handle,
        values: *mut *mut c_void,
        _: *mut *mut c_void,
    ) -> c_int {
        if STARTS.fetch_sub(1, Ordering::SeqCst) <= 0 {
            return 700;
        }
        unsafe {
            let value = |i| *(*values.add(i)).cast::<u64>();
            if CStr::from_ptr(function.cast()) == c"convolve_step" {
                let sizes = &*(value(0) as *const convolve::Sizes);
                for index in 0..(blocks * threads) as usize {
                    let index = value(6) as usize + index;
                    let sources = [value(1) as *const convolve::Four, value(2) as *const convolve::Four];
                    convolve::convolve(sizes, sources, value(3) as _, value(4) as _, value(5) as _, index);
                }
                return 0;
            }
            let (job, first_tile, samples) = (*(value(1) as *const Job), value(3) as u32, value(5));
            assert_eq!(threads, 64);
            for i in 0..job.width * job.height {
                let tile = i / job.width / 8 * job.width.div_ceil(8) + i % job.width / 8;
                if (first_tile..first_tile + blocks).contains(&tile) {
                    for k in 0..job.pass_stride {
                        *(value(2) as *mut f32).add((i * job.pass_stride + k) as usize) += samples as f32;
                    }
                }
            }
        }
        0
    }

    static ALL: Functions = Functions {
        init,
        device_count: number,
        device,
        device_name,
        device_attribute: attribute,
        context_flags,
        context_retain: context,
        context_release,
        context_use: handle,
        driver_version: number,
        link_create,
        link_add,
        link_complete,
        link_destroy: handle,
        module_load,
        module_unload: handle,
        module_function,
        event_create,
        event_destroy: handle,
        event_record: two,
        event_wait: handle,
        event_time,
        line_create: event_create,
        line_destroy: handle,
        line_wait,
        allocate,
        free,
        to_card,
        from_card,
        launch,
    };

    pub fn card() -> Arc<Card> {
        Arc::new(unsafe { Card::with(&ALL, 0, "pretended".into(), "a program", None) }.unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_comes_back_or_not_at_all() {
        let folder = std::env::temp_dir().join(format!("render-cuda-{}", std::process::id()));
        let path = folder.join("card.bin");
        store(&path, b"a program").unwrap();
        let mut file = std::fs::read(&path).unwrap();
        assert_eq!(whole(&file), Some(&b"a program"[..]));
        file[3] ^= 1;
        assert_eq!(whole(&file), None);
        assert_eq!(whole(&file[..5]), None);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
