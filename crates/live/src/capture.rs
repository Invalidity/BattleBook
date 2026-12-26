//! Live capture through Npcap (Windows) or libpcap (Linux), loaded when the
//! probe starts so a missing driver gives a message instead of a crash.
//!
//! Read-only by construction: only the receiving functions are loaded.
//! Nothing that sends or injects packets is ever looked up, adapters are
//! opened without promiscuous mode (only this PC's own traffic), and the
//! filter is plain `tcp`.

use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_int, c_long, c_uint, c_void};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;

const ERRBUF_SIZE: usize = 256;
const SNAPLEN: c_int = 65_535;
const TIMEOUT_MS: c_int = 200;
const NETMASK_UNKNOWN: c_uint = 0xffff_ffff;
const IF_LOOPBACK: c_uint = 0x1;
const AF_INET: u16 = 2;
#[cfg(windows)]
const AF_INET6: u16 = 23;
#[cfg(not(windows))]
const AF_INET6: u16 = 10;

#[repr(C)]
struct PcapIf {
    next: *mut PcapIf,
    name: *mut c_char,
    description: *mut c_char,
    addresses: *mut PcapAddr,
    flags: c_uint,
}

#[repr(C)]
struct PcapAddr {
    next: *mut PcapAddr,
    addr: *mut SockAddr,
    netmask: *mut SockAddr,
    broadaddr: *mut SockAddr,
    dstaddr: *mut SockAddr,
}

#[repr(C)]
struct SockAddr {
    family: u16,
    data: [u8; 14],
}

#[repr(C)]
struct TimeVal {
    sec: c_long,
    usec: c_long,
}

#[repr(C)]
struct PktHdr {
    ts: TimeVal,
    caplen: u32,
    len: u32,
}

#[repr(C)]
struct BpfProgram {
    len: c_uint,
    insns: *mut c_void,
}

type Pcap = c_void;

/// The receiving half of the pcap API, and nothing else.
struct Api {
    _lib: Library,
    findalldevs: unsafe extern "C" fn(*mut *mut PcapIf, *mut c_char) -> c_int,
    freealldevs: unsafe extern "C" fn(*mut PcapIf),
    open_live: unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, *mut c_char) -> *mut Pcap,
    datalink: unsafe extern "C" fn(*mut Pcap) -> c_int,
    compile:
        unsafe extern "C" fn(*mut Pcap, *mut BpfProgram, *const c_char, c_int, c_uint) -> c_int,
    setfilter: unsafe extern "C" fn(*mut Pcap, *mut BpfProgram) -> c_int,
    freecode: unsafe extern "C" fn(*mut BpfProgram),
    next_ex: unsafe extern "C" fn(*mut Pcap, *mut *mut PktHdr, *mut *const u8) -> c_int,
    geterr: unsafe extern "C" fn(*mut Pcap) -> *mut c_char,
    close: unsafe extern "C" fn(*mut Pcap),
    lib_version: unsafe extern "C" fn() -> *const c_char,
}

/// A network adapter the probe can read from.
#[derive(Debug, Clone)]
pub struct Adapter {
    pub name: String,
    pub description: String,
    pub addresses: Vec<IpAddr>,
}

/// A captured frame, sent from a capture thread.
#[derive(Debug)]
pub struct Frame {
    /// Wall-clock time in seconds.
    pub at: f64,
    pub linktype: u32,
    pub bytes: Vec<u8>,
}

/// Messages from capture threads.
#[derive(Debug)]
pub enum Event {
    Frame(Frame),
    /// An adapter couldn't be opened or stopped with an error.
    Problem(String),
}

/// Npcap or libpcap, loaded and ready.
#[derive(Clone)]
pub struct Capture {
    api: Arc<Api>,
}

// The pcap functions are safe to call from several threads as long as each
// capture handle stays on one thread, which `start` does.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

impl Capture {
    /// Loads Npcap or libpcap. The error says what to install.
    pub fn load() -> Result<Self, String> {
        let lib = open_library()?;
        // SAFETY: the signatures match the libpcap 1.x headers.
        let api = unsafe {
            Api {
                findalldevs: *lib.get(b"pcap_findalldevs\0").map_err(missing)?,
                freealldevs: *lib.get(b"pcap_freealldevs\0").map_err(missing)?,
                open_live: *lib.get(b"pcap_open_live\0").map_err(missing)?,
                datalink: *lib.get(b"pcap_datalink\0").map_err(missing)?,
                compile: *lib.get(b"pcap_compile\0").map_err(missing)?,
                setfilter: *lib.get(b"pcap_setfilter\0").map_err(missing)?,
                freecode: *lib.get(b"pcap_freecode\0").map_err(missing)?,
                next_ex: *lib.get(b"pcap_next_ex\0").map_err(missing)?,
                geterr: *lib.get(b"pcap_geterr\0").map_err(missing)?,
                close: *lib.get(b"pcap_close\0").map_err(missing)?,
                lib_version: *lib.get(b"pcap_lib_version\0").map_err(missing)?,
                _lib: lib,
            }
        };
        Ok(Self { api: Arc::new(api) })
    }

    /// The driver's own version line, for example "Npcap version 1.80".
    pub fn version(&self) -> String {
        // SAFETY: returns a static string.
        unsafe { text((self.api.lib_version)()) }
    }

    /// Adapters that have an address and aren't loopback.
    pub fn adapters(&self) -> Result<Vec<Adapter>, String> {
        let mut errbuf = [0 as c_char; ERRBUF_SIZE];
        let mut list: *mut PcapIf = std::ptr::null_mut();
        // SAFETY: pcap fills `list`, which is freed below.
        unsafe {
            if (self.api.findalldevs)(&mut list, errbuf.as_mut_ptr()) != 0 {
                return Err(format!(
                    "Couldn't list network adapters: {}",
                    text(errbuf.as_ptr())
                ));
            }
            let mut adapters = Vec::new();
            let mut item = list;
            while let Some(dev) = item.as_ref() {
                let addresses = addresses(dev.addresses);
                if dev.flags & IF_LOOPBACK == 0 && !addresses.is_empty() {
                    adapters.push(Adapter {
                        name: text(dev.name),
                        description: text(dev.description),
                        addresses,
                    });
                }
                item = dev.next;
            }
            (self.api.freealldevs)(list);
            Ok(adapters)
        }
    }

    /// Starts one reading thread per adapter. Each sends frames to `tx` until
    /// `stop` is set.
    pub fn start(
        &self,
        adapters: &[Adapter],
        tx: Sender<Event>,
        stop: Arc<AtomicBool>,
    ) -> Vec<JoinHandle<()>> {
        adapters
            .iter()
            .map(|adapter| {
                let api = self.api.clone();
                let tx = tx.clone();
                let stop = stop.clone();
                let adapter = adapter.clone();
                std::thread::spawn(move || {
                    if let Err(problem) = read_adapter(&api, &adapter, &tx, &stop) {
                        let _ = tx.send(Event::Problem(problem));
                    }
                })
            })
            .collect()
    }
}

fn read_adapter(
    api: &Api,
    adapter: &Adapter,
    tx: &Sender<Event>,
    stop: &AtomicBool,
) -> Result<(), String> {
    let label = if adapter.description.is_empty() {
        &adapter.name
    } else {
        &adapter.description
    };
    let name = CString::new(adapter.name.clone()).map_err(|e| e.to_string())?;
    let filter = CString::new("tcp").expect("no null byte");
    let mut errbuf = [0 as c_char; ERRBUF_SIZE];
    // SAFETY: the handle is used on this thread only and closed before return.
    unsafe {
        // Promiscuous mode off: only traffic to and from this PC.
        let handle = (api.open_live)(name.as_ptr(), SNAPLEN, 0, TIMEOUT_MS, errbuf.as_mut_ptr());
        if handle.is_null() {
            return Err(format!("Couldn't open {label}: {}", text(errbuf.as_ptr())));
        }
        let mut program = BpfProgram {
            len: 0,
            insns: std::ptr::null_mut(),
        };
        if (api.compile)(handle, &mut program, filter.as_ptr(), 1, NETMASK_UNKNOWN) != 0
            || (api.setfilter)(handle, &mut program) != 0
        {
            let problem = format!(
                "Couldn't set the tcp filter on {label}: {}",
                text((api.geterr)(handle))
            );
            (api.close)(handle);
            return Err(problem);
        }
        (api.freecode)(&mut program);
        let linktype = (api.datalink)(handle) as u32;
        let mut result = Ok(());
        while !stop.load(Ordering::Relaxed) {
            let mut header: *mut PktHdr = std::ptr::null_mut();
            let mut data: *const u8 = std::ptr::null();
            match (api.next_ex)(handle, &mut header, &mut data) {
                1 => {
                    let h = &*header;
                    let bytes = std::slice::from_raw_parts(data, h.caplen as usize).to_vec();
                    let at = h.ts.sec as f64 + h.ts.usec as f64 / 1e6;
                    if tx
                        .send(Event::Frame(Frame {
                            at,
                            linktype,
                            bytes,
                        }))
                        .is_err()
                    {
                        break;
                    }
                }
                0 => {}
                _ => {
                    result = Err(format!(
                        "Reading {label} stopped: {}",
                        text((api.geterr)(handle))
                    ));
                    break;
                }
            }
        }
        (api.close)(handle);
        result
    }
}

unsafe fn addresses(mut item: *mut PcapAddr) -> Vec<IpAddr> {
    let mut out = Vec::new();
    // SAFETY: walks pcap's own list, which outlives this call.
    unsafe {
        while let Some(a) = item.as_ref() {
            if let Some(sa) = a.addr.as_ref() {
                if sa.family == AF_INET {
                    let d = sa.data;
                    out.push(IpAddr::V4(Ipv4Addr::new(d[2], d[3], d[4], d[5])));
                } else if sa.family == AF_INET6 {
                    // sockaddr_in6: family, port, flowinfo, then 16 address bytes.
                    let bytes = std::slice::from_raw_parts((a.addr as *const u8).add(8), 16);
                    if let Ok(b) = <[u8; 16]>::try_from(bytes) {
                        out.push(IpAddr::V6(Ipv6Addr::from(b)));
                    }
                }
            }
            item = a.next;
        }
    }
    out
}

unsafe fn text(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: pcap returns null-terminated strings.
    unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() }
}

fn missing(e: libloading::Error) -> String {
    format!(
        "The capture driver is missing a function Record session needs. Update Npcap or libpcap, then restart BattleBook. {e}"
    )
}

#[cfg(windows)]
fn open_library() -> Result<Library, String> {
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32};
    // Only Npcap's own folder, never the current or program folder, so a
    // planted wpcap.dll can't be picked up.
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let path = std::path::Path::new(&root)
        .join("System32")
        .join("Npcap")
        .join("wpcap.dll");
    // SAFETY: loading Npcap runs its DLL start-up code, which is expected.
    unsafe {
        libloading::os::windows::Library::load_with_flags(
            &path,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    }
    .map(Library::from)
    .map_err(|_| {
        "Record session and the overlay need Npcap, which isn't installed. It's free for personal use from npcap.com. Install it, then restart BattleBook.".into()
    })
}

#[cfg(not(windows))]
fn open_library() -> Result<Library, String> {
    let mut last = String::new();
    for name in ["libpcap.so.1", "libpcap.so.0.8", "libpcap.so"] {
        // SAFETY: loading libpcap runs its start-up code, which is expected.
        match unsafe { Library::new(name) } {
            Ok(lib) => return Ok(lib),
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!(
        "Record session and the overlay need libpcap, which isn't installed. Install your distribution's libpcap package, then restart BattleBook. {last}"
    ))
}
