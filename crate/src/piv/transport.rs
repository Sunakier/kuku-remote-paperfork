//! Zero-static-link cross-platform PC/SC transport (`winscard.dll`, `PCSC.framework`,
//! `dlopen("libpcsclite.so.1")`) + software-emulated `MockPivCard` for unit testing (`docs/22` §7).

#[cfg(any(test, feature = "piv-mock"))]
use std::collections::HashMap;
#[cfg(all(
    any(target_os = "windows", target_os = "macos", target_os = "linux"),
    not(target_os = "windows")
))]
use std::ffi::CStr;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
use std::ffi::{CString, c_char, c_void};
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
use std::ptr;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
use std::sync::{Arc, OnceLock};

#[cfg(any(test, feature = "piv-mock"))]
use ring::rand::SystemRandom;
#[cfg(any(test, feature = "piv-mock"))]
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
#[cfg(any(test, feature = "piv-mock"))]
use subtle::ConstantTimeEq;

#[cfg(any(test, feature = "piv-mock"))]
use super::apdu::{
    DEFAULT_FACTORY_MANAGEMENT_KEY_9B, PIV_AID, PIV_ALG_3DES_ECB, PIV_ALG_ECC_P256, PIV_KEY_MGMT,
    PIV_KEY_PIN, PRINTED_INFO_OBJ, PivSlot, encode_tlv, parse_ber_tlv_find, parse_tlv_len,
    tdes_ecb_encrypt_block,
};
use super::apdu::PivCardTransport;

// ============================================================================
// Platform-exact PC/SC C ABI Types & Constants (Desktop: Windows/macOS/Linux)
// ============================================================================

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
mod pcsc_impl {
    use super::*;

#[cfg(target_os = "windows")]
pub type ScardContext = usize;
#[cfg(target_os = "windows")]
pub type ScardHandle = usize;
#[cfg(target_os = "windows")]
pub type ScardDword = u32;
#[cfg(target_os = "windows")]
pub type ScardResult = i32;

#[cfg(target_os = "macos")]
pub type ScardContext = i32;
#[cfg(target_os = "macos")]
pub type ScardHandle = i32;
#[cfg(target_os = "macos")]
pub type ScardDword = u32;
#[cfg(target_os = "macos")]
pub type ScardResult = i32;

#[cfg(target_os = "linux")]
pub type ScardContext = libc::c_long;
#[cfg(target_os = "linux")]
pub type ScardHandle = libc::c_long;
#[cfg(target_os = "linux")]
pub type ScardDword = libc::c_ulong;
#[cfg(target_os = "linux")]
pub type ScardResult = libc::c_long;

pub const SCARD_S_SUCCESS: ScardResult = 0;
pub const SCARD_E_NO_READERS_AVAILABLE: u32 = 0x8010_002E;
pub const SCARD_E_TIMEOUT: u32 = 0x8010_000A;
pub const SCARD_SCOPE_USER: ScardDword = 0;
pub const SCARD_SHARE_SHARED: ScardDword = 2;
pub const SCARD_PROTOCOL_T0: ScardDword = 1;
pub const SCARD_PROTOCOL_T1: ScardDword = 2;
pub const SCARD_LEAVE_CARD: ScardDword = 0;
pub const SCARD_STATE_UNAWARE: ScardDword = 0x0000_0000;
pub const SCARD_STATE_CHANGED: ScardDword = 0x0000_0002;
pub const SCARD_STATE_EMPTY: ScardDword = 0x0000_0010;
pub const SCARD_STATE_PRESENT: ScardDword = 0x0000_0020;

#[cfg(target_os = "macos")]
#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct ScardIoRequest {
    pub dw_protocol: ScardDword,
    pub cb_pci_length: ScardDword,
}

#[cfg(not(target_os = "macos"))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScardIoRequest {
    pub dw_protocol: ScardDword,
    pub cb_pci_length: ScardDword,
}

#[cfg(target_os = "macos")]
#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct ScardReaderStateA {
    pub sz_reader: *const c_char,
    pub pv_user_data: *mut c_void,
    pub dw_current_state: ScardDword,
    pub dw_event_state: ScardDword,
    pub cb_atr: ScardDword,
    pub rgb_atr: [u8; 33],
}

#[cfg(not(target_os = "macos"))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScardReaderStateA {
    pub sz_reader: *const c_char,
    pub pv_user_data: *mut c_void,
    pub dw_current_state: ScardDword,
    pub dw_event_state: ScardDword,
    pub cb_atr: ScardDword,
    #[cfg(target_os = "windows")]
    pub rgb_atr: [u8; 36],
    #[cfg(not(target_os = "windows"))]
    pub rgb_atr: [u8; 33],
}

impl Default for ScardReaderStateA {
    fn default() -> Self {
        Self {
            sz_reader: ptr::null(),
            pv_user_data: ptr::null_mut(),
            dw_current_state: SCARD_STATE_UNAWARE,
            dw_event_state: 0,
            cb_atr: 0,
            #[cfg(target_os = "windows")]
            rgb_atr: [0u8; 36],
            #[cfg(not(target_os = "windows"))]
            rgb_atr: [0u8; 33],
        }
    }
}

type FnEstablishContext = unsafe extern "system" fn(
    ScardDword,
    *const c_void,
    *const c_void,
    *mut ScardContext,
) -> ScardResult;
type FnReleaseContext = unsafe extern "system" fn(ScardContext) -> ScardResult;
type FnListReadersA = unsafe extern "system" fn(
    ScardContext,
    *const c_char,
    *mut c_char,
    *mut ScardDword,
) -> ScardResult;
type FnConnectA = unsafe extern "system" fn(
    ScardContext,
    *const c_char,
    ScardDword,
    ScardDword,
    *mut ScardHandle,
    *mut ScardDword,
) -> ScardResult;
type FnDisconnect = unsafe extern "system" fn(ScardHandle, ScardDword) -> ScardResult;
type FnTransmit = unsafe extern "system" fn(
    ScardHandle,
    *const ScardIoRequest,
    *const u8,
    ScardDword,
    *mut ScardIoRequest,
    *mut u8,
    *mut ScardDword,
) -> ScardResult;
type FnGetStatusChangeA = unsafe extern "system" fn(
    ScardContext,
    ScardDword,
    *mut ScardReaderStateA,
    ScardDword,
) -> ScardResult;
type FnCancel = unsafe extern "system" fn(ScardContext) -> ScardResult;
type FnBeginTransaction = unsafe extern "system" fn(ScardHandle) -> ScardResult;
type FnEndTransaction = unsafe extern "system" fn(ScardHandle, ScardDword) -> ScardResult;

pub struct PcscApi {
    establish_context: FnEstablishContext,
    release_context: FnReleaseContext,
    list_readers: FnListReadersA,
    connect: FnConnectA,
    disconnect: FnDisconnect,
    transmit: FnTransmit,
    get_status_change: FnGetStatusChangeA,
    cancel: Option<FnCancel>,
    begin_transaction: Option<FnBeginTransaction>,
    end_transaction: Option<FnEndTransaction>,
}

unsafe impl Send for PcscApi {}
unsafe impl Sync for PcscApi {}

static PCSC_API: OnceLock<Result<Arc<PcscApi>, String>> = OnceLock::new();

#[cfg(target_os = "windows")]
unsafe fn load_pcsc_api_inner() -> Result<Arc<PcscApi>, String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemDirectoryA(lp_buffer: *mut u8, u_size: u32) -> u32;
        fn LoadLibraryA(lp_lib_file_name: *const c_char) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *const c_void;
    }

    let mut sys_dir_buf = [0u8; 512];
    let dir_len = unsafe { GetSystemDirectoryA(sys_dir_buf.as_mut_ptr(), sys_dir_buf.len() as u32) };
    if dir_len == 0 || (dir_len as usize) >= sys_dir_buf.len() {
        return Err("GetSystemDirectoryA 失败，无法安全定位 System32\\winscard.dll".into());
    }
    let sys_dir = std::str::from_utf8(&sys_dir_buf[..dir_len as usize])
        .map_err(|_| "System32 路径非有效 UTF-8".to_owned())?;
    let full_dll_path = format!("{}\\winscard.dll", sys_dir.trim_end_matches('\\'));
    let c_dll_path = CString::new(full_dll_path)
        .map_err(|_| "winscard.dll 路径包含非法 NUL 字节".to_owned())?;
    let handle = unsafe { LoadLibraryA(c_dll_path.as_ptr()) };
    if handle.is_null() {
        return Err("winscard.dll 不可用，无法访问智能卡服务".into());
    }
    macro_rules! load_sym {
        ($name:literal, $ty:ty) => {{
            let sym = unsafe { GetProcAddress(handle, $name.as_ptr()) };
            if sym.is_null() {
                return Err(format!("winscard.dll 缺少符号 {:?}", $name));
            }
            unsafe { std::mem::transmute::<*const c_void, $ty>(sym) }
        }};
    }
    macro_rules! load_opt_sym {
        ($name:literal, $ty:ty) => {{
            let sym = unsafe { GetProcAddress(handle, $name.as_ptr()) };
            if sym.is_null() {
                None
            } else {
                Some(unsafe { std::mem::transmute::<*const c_void, $ty>(sym) })
            }
        }};
    }
    Ok(Arc::new(PcscApi {
        establish_context: load_sym!(c"SCardEstablishContext", FnEstablishContext),
        release_context: load_sym!(c"SCardReleaseContext", FnReleaseContext),
        list_readers: load_sym!(c"SCardListReadersA", FnListReadersA),
        connect: load_sym!(c"SCardConnectA", FnConnectA),
        disconnect: load_sym!(c"SCardDisconnect", FnDisconnect),
        transmit: load_sym!(c"SCardTransmit", FnTransmit),
        get_status_change: load_sym!(c"SCardGetStatusChangeA", FnGetStatusChangeA),
        cancel: load_opt_sym!(c"SCardCancel", FnCancel),
        begin_transaction: load_opt_sym!(c"SCardBeginTransaction", FnBeginTransaction),
        end_transaction: load_opt_sym!(c"SCardEndTransaction", FnEndTransaction),
    }))
}

#[cfg(not(target_os = "windows"))]
unsafe fn load_pcsc_api_inner() -> Result<Arc<PcscApi>, String> {
    #[cfg(target_os = "macos")]
    let candidates: [&CStr; 1] = [c"/System/Library/Frameworks/PCSC.framework/PCSC"];
    #[cfg(not(target_os = "macos"))]
    let candidates: [&CStr; 2] = [c"libpcsclite.so.1", c"libpcsclite.so"];

    let mut handle: *mut c_void = ptr::null_mut();
    for path in candidates {
        let h = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
        if !h.is_null() {
            handle = h;
            break;
        }
    }
    if handle.is_null() {
        #[cfg(target_os = "macos")]
        return Err("未能加载系统 PCSC.framework".into());
        #[cfg(not(target_os = "macos"))]
        return Err("未检测到 libpcsclite.so.1（请安装 pcscd / libpcsclite1 以使用硬件安全密钥）".into());
    }

    macro_rules! load_sym {
        ($name:literal, $ty:ty) => {{
            let sym = unsafe { libc::dlsym(handle, $name.as_ptr()) };
            if sym.is_null() {
                return Err(format!("PC/SC 动态库缺少符号 {:?}", $name));
            }
            unsafe { std::mem::transmute::<*mut c_void, $ty>(sym) }
        }};
    }
    macro_rules! load_opt_sym {
        ($name:literal, $ty:ty) => {{
            let sym = unsafe { libc::dlsym(handle, $name.as_ptr()) };
            if sym.is_null() {
                None
            } else {
                Some(unsafe { std::mem::transmute::<*mut c_void, $ty>(sym) })
            }
        }};
    }
    Ok(Arc::new(PcscApi {
        establish_context: load_sym!(c"SCardEstablishContext", FnEstablishContext),
        release_context: load_sym!(c"SCardReleaseContext", FnReleaseContext),
        list_readers: load_sym!(c"SCardListReaders", FnListReadersA),
        connect: load_sym!(c"SCardConnect", FnConnectA),
        disconnect: load_sym!(c"SCardDisconnect", FnDisconnect),
        transmit: load_sym!(c"SCardTransmit", FnTransmit),
        get_status_change: load_sym!(c"SCardGetStatusChange", FnGetStatusChangeA),
        cancel: load_opt_sym!(c"SCardCancel", FnCancel),
        begin_transaction: load_opt_sym!(c"SCardBeginTransaction", FnBeginTransaction),
        end_transaction: load_opt_sym!(c"SCardEndTransaction", FnEndTransaction),
    }))
}

pub fn load_pcsc_api() -> Result<Arc<PcscApi>, String> {
    PCSC_API
        .get_or_init(|| unsafe { load_pcsc_api_inner() })
        .clone()
}

struct PcscContextInner {
    api: Arc<PcscApi>,
    ctx: ScardContext,
}

impl Drop for PcscContextInner {
    fn drop(&mut self) {
        unsafe {
            let _ = (self.api.release_context)(self.ctx);
        }
    }
}

#[derive(Clone)]
pub struct PcscContext {
    inner: Arc<PcscContextInner>,
}

impl PcscContext {
    pub fn establish() -> Result<Self, String> {
        let api = load_pcsc_api()?;
        let mut ctx: ScardContext = 0;
        let rc = unsafe {
            (api.establish_context)(SCARD_SCOPE_USER, ptr::null(), ptr::null(), &mut ctx)
        };
        if rc != SCARD_S_SUCCESS {
            return Err(format!("SCardEstablishContext failed: 0x{:08X}", rc as u32));
        }
        Ok(Self {
            inner: Arc::new(PcscContextInner { api, ctx }),
        })
    }

    pub fn raw_ctx(&self) -> ScardContext {
        self.inner.ctx
    }

    pub fn api(&self) -> &Arc<PcscApi> {
        &self.inner.api
    }

    pub fn cancel(&self) {
        if let Some(cancel_fn) = self.inner.api.cancel {
            unsafe {
                let _ = cancel_fn(self.inner.ctx);
            }
        }
    }

    pub fn list_readers(&self) -> Result<Vec<String>, String> {
        let mut len: ScardDword = 0;
        let rc = unsafe {
            (self.inner.api.list_readers)(self.inner.ctx, ptr::null(), ptr::null_mut(), &mut len)
        };
        if (rc as u32) == SCARD_E_NO_READERS_AVAILABLE || len == 0 {
            return Ok(Vec::new());
        }
        if rc != SCARD_S_SUCCESS {
            return Err(format!("SCardListReaders(size) failed: 0x{:08X}", rc as u32));
        }
        let mut buf = vec![0u8; len as usize];
        let rc2 = unsafe {
            (self.inner.api.list_readers)(
                self.inner.ctx,
                ptr::null(),
                buf.as_mut_ptr().cast::<c_char>(),
                &mut len,
            )
        };
        if (rc2 as u32) == SCARD_E_NO_READERS_AVAILABLE {
            return Ok(Vec::new());
        }
        if rc2 != SCARD_S_SUCCESS {
            return Err(format!("SCardListReaders failed: 0x{:08X}", rc2 as u32));
        }
        let mut readers = Vec::new();
        for slice in buf[..(len as usize).min(buf.len())].split(|&b| b == 0) {
            if slice.is_empty() {
                break;
            }
            if let Ok(name) = std::str::from_utf8(slice) {
                readers.push(name.to_owned());
            }
        }
        Ok(readers)
    }

    pub fn get_status_change(
        &self,
        timeout_ms: u32,
        states: &mut [ScardReaderStateA],
    ) -> Result<bool, String> {
        if states.is_empty() {
            return Ok(false);
        }
        let rc = unsafe {
            (self.inner.api.get_status_change)(
                self.inner.ctx,
                timeout_ms as ScardDword,
                states.as_mut_ptr(),
                states.len() as ScardDword,
            )
        };
        if (rc as u32) == SCARD_E_TIMEOUT {
            return Ok(false);
        }
        if rc != SCARD_S_SUCCESS {
            return Err(format!("SCardGetStatusChange failed: 0x{:08X}", rc as u32));
        }
        Ok(true)
    }

    pub fn connect_reader(&self, reader: &str) -> Result<PcscCard, String> {
        let c_reader = CString::new(reader).map_err(|_| "invalid reader name".to_owned())?;
        let mut handle: ScardHandle = 0;
        let mut active_proto: ScardDword = 0;
        let rc = unsafe {
            (self.inner.api.connect)(
                self.inner.ctx,
                c_reader.as_ptr(),
                SCARD_SHARE_SHARED,
                SCARD_PROTOCOL_T0 | SCARD_PROTOCOL_T1,
                &mut handle,
                &mut active_proto,
            )
        };
        if rc != SCARD_S_SUCCESS {
            return Err(format!("SCardConnect({reader}) failed: 0x{:08X}", rc as u32));
        }

        let mut atr_hex = String::new();
        let mut st = ScardReaderStateA {
            sz_reader: c_reader.as_ptr(),
            dw_current_state: SCARD_STATE_UNAWARE,
            ..Default::default()
        };
        if self.get_status_change(0, std::slice::from_mut(&mut st)).is_ok() && st.cb_atr > 0 {
            let n = (st.cb_atr as usize).min(st.rgb_atr.len());
            atr_hex = kuku_proto::hex_encode(&st.rgb_atr[..n]);
        }

        Ok(PcscCard {
            ctx: self.clone(),
            handle,
            active_proto,
            reader_name: reader.to_owned(),
            atr_hex,
            tx_depth: 0,
        })
    }
}

pub struct PcscCard {
    ctx: PcscContext,
    handle: ScardHandle,
    active_proto: ScardDword,
    reader_name: String,
    atr_hex: String,
    tx_depth: usize,
}

impl PcscCard {
    /// Acquires an RAII exclusive PC/SC transaction (`SCardBeginTransaction` / `SCardEndTransaction`).
    pub fn begin_transaction(&mut self) -> Result<PcscTransaction<'_>, String> {
        <Self as PivCardTransport>::begin_transaction(self)?;
        Ok(PcscTransaction { card: self })
    }
}

pub struct PcscTransaction<'a> {
    card: &'a mut PcscCard,
}

impl std::ops::Deref for PcscTransaction<'_> {
    type Target = PcscCard;
    fn deref(&self) -> &Self::Target {
        self.card
    }
}

impl std::ops::DerefMut for PcscTransaction<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.card
    }
}

impl PivCardTransport for PcscTransaction<'_> {
    fn reader_name(&self) -> &str {
        self.card.reader_name()
    }

    fn atr_hex(&self) -> String {
        self.card.atr_hex()
    }

    fn transmit_apdu(&mut self, apdu: &[u8]) -> Result<Vec<u8>, String> {
        self.card.transmit_apdu(apdu)
    }

    fn begin_transaction(&mut self) -> Result<(), String> {
        <PcscCard as PivCardTransport>::begin_transaction(self.card)
    }

    fn end_transaction(&mut self) {
        <PcscCard as PivCardTransport>::end_transaction(self.card);
    }
}

impl Drop for PcscTransaction<'_> {
    fn drop(&mut self) {
        <PcscCard as PivCardTransport>::end_transaction(self.card);
    }
}

impl PivCardTransport for PcscCard {
    fn reader_name(&self) -> &str {
        &self.reader_name
    }

    fn atr_hex(&self) -> String {
        self.atr_hex.clone()
    }

    fn begin_transaction(&mut self) -> Result<(), String> {
        if self.tx_depth == 0
            && let Some(begin_fn) = self.ctx.api().begin_transaction
        {
            let rc = unsafe { begin_fn(self.handle) };
            if rc != SCARD_S_SUCCESS {
                return Err(format!("SCardBeginTransaction failed: 0x{:08X}", rc as u32));
            }
        }
        self.tx_depth += 1;
        Ok(())
    }

    fn end_transaction(&mut self) {
        if self.tx_depth == 0 {
            return;
        }
        self.tx_depth -= 1;
        if self.tx_depth == 0
            && let Some(end_fn) = self.ctx.api().end_transaction
        {
            unsafe {
                let _ = end_fn(self.handle, SCARD_LEAVE_CARD);
            }
        }
    }

    fn transmit_apdu(&mut self, apdu: &[u8]) -> Result<Vec<u8>, String> {
        let pci = ScardIoRequest {
            dw_protocol: self.active_proto,
            cb_pci_length: std::mem::size_of::<ScardIoRequest>() as ScardDword,
        };
        let mut rx = vec![0u8; 4096];
        let mut rx_len = rx.len() as ScardDword;
        let rc = unsafe {
            (self.ctx.api().transmit)(
                self.handle,
                &pci,
                apdu.as_ptr(),
                apdu.len() as ScardDword,
                ptr::null_mut(),
                rx.as_mut_ptr(),
                &mut rx_len,
            )
        };
        if rc != SCARD_S_SUCCESS {
            return Err(format!("SCardTransmit failed: 0x{:08X}", rc as u32));
        }
        rx.truncate((rx_len as usize).min(rx.len()));
        Ok(rx)
    }
}

impl Drop for PcscCard {
    fn drop(&mut self) {
        while self.tx_depth > 0 {
            <Self as PivCardTransport>::end_transaction(self);
        }
        unsafe {
            let _ = (self.ctx.api().disconnect)(self.handle, SCARD_LEAVE_CARD);
        }
    }
}

pub fn list_piv_readers() -> Result<Vec<String>, String> {
    let ctx = PcscContext::establish()?;
    ctx.list_readers()
}

pub fn connect_first_piv_card() -> Result<Option<(PcscContext, PcscCard)>, String> {
    let ctx = PcscContext::establish()?;
    let readers = ctx.list_readers()?;
    for reader in readers {
        if let Ok(mut card) = ctx.connect_reader(&reader)
            && crate::piv::apdu::select_piv_applet(&mut card).is_ok()
        {
            return Ok(Some((ctx, card)));
        }
    }
    Ok(None)
}
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub use pcsc_impl::*;

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod pcsc_stub {
    use super::PivCardTransport;

    #[derive(Clone, Default)]
    pub struct PcscContext;

    impl PcscContext {
        pub fn establish() -> Result<Self, String> {
            Err("PC/SC 硬件安全密钥仅支持 Windows / macOS / Linux 桌面平台".into())
        }

        pub fn list_readers(&self) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }

        pub fn connect_reader(&self, _reader: &str) -> Result<PcscCard, String> {
            Err("PC/SC 硬件安全密钥仅支持桌面平台".into())
        }
    }

    pub struct PcscCard {
        reader_name: String,
    }

    impl PivCardTransport for PcscCard {
        fn reader_name(&self) -> &str {
            &self.reader_name
        }

        fn atr_hex(&self) -> String {
            String::new()
        }

        fn transmit_apdu(&mut self, _apdu: &[u8]) -> Result<Vec<u8>, String> {
            Err("PC/SC 硬件安全密钥仅支持桌面平台".into())
        }
    }

    pub fn list_piv_readers() -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    pub fn connect_first_piv_card() -> Result<Option<(PcscContext, PcscCard)>, String> {
        Ok(None)
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub use pcsc_stub::*;

// ============================================================================
// Software-Emulated MockPivCard (Full APDU + ring P-256 ECDSA/ECDH + 9B 3DES)
// ============================================================================

#[cfg(any(test, feature = "piv-mock"))]
mod mock_piv {
    use super::*;
    use crate::{zeroize_bytes, zeroize_string};

struct MockKeySlot {
    pkcs8_der: Vec<u8>,
    pub_sec1: Vec<u8>,
    scalar_d: [u8; 32],
}

impl Drop for MockKeySlot {
    fn drop(&mut self) {
        zeroize_bytes(&mut self.pkcs8_der);
        zeroize_bytes(&mut self.scalar_d);
    }
}

pub struct MockPivCard {
    reader: String,
    atr: String,
    piv_selected: bool,
    pin: String,
    pin_retries: u8,
    pin_verified: bool,
    mgmt_key: [u8; 24],
    pending_9b_witness: Option<[u8; 8]>,
    mgmt_authenticated: bool,
    slots: HashMap<u8, MockKeySlot>,
    data_objects: HashMap<[u8; 3], Vec<u8>>,
    chained_buf: Vec<u8>,
    pending_get_response: Vec<u8>,
    max_response_chunk: Option<usize>,
    force_wrong_le_once: Option<u8>,
    reject_vendor_policy_tags: bool,
}

impl Drop for MockPivCard {
    fn drop(&mut self) {
        zeroize_string(&mut self.pin);
        zeroize_bytes(&mut self.mgmt_key);
        if let Some(ref mut w) = self.pending_9b_witness {
            zeroize_bytes(w);
        }
    }
}

impl MockPivCard {
    pub fn new(reader: &str, initial_pin: &str) -> Self {
        Self {
            reader: reader.to_owned(),
            atr: "3B8D80018073C021C057597562694B6579E6".to_owned(),
            piv_selected: false,
            pin: initial_pin.to_owned(),
            pin_retries: 3,
            pin_verified: false,
            mgmt_key: DEFAULT_FACTORY_MANAGEMENT_KEY_9B,
            pending_9b_witness: None,
            mgmt_authenticated: false,
            slots: HashMap::new(),
            data_objects: HashMap::new(),
            chained_buf: Vec::new(),
            pending_get_response: Vec::new(),
            max_response_chunk: None,
            force_wrong_le_once: None,
            reject_vendor_policy_tags: false,
        }
    }

    pub fn set_pin_retries_for_test(&mut self, retries: u8) {
        self.pin_retries = retries;
    }

    pub fn set_mgmt_key_for_test(&mut self, key_24: &[u8; 24]) {
        self.mgmt_key = *key_24;
    }

    pub fn is_mgmt_authenticated(&self) -> bool {
        self.mgmt_authenticated
    }

    pub fn set_max_response_chunk_for_test(&mut self, max_chunk: Option<usize>) {
        self.max_response_chunk = max_chunk;
    }

    pub fn set_force_wrong_le_once_for_test(&mut self, expected_le: Option<u8>) {
        self.force_wrong_le_once = expected_le;
    }

    pub fn set_reject_vendor_policy_tags_for_test(&mut self, reject: bool) {
        self.reject_vendor_policy_tags = reject;
    }

    pub fn seed_printed_info_raw_for_test(&mut self, raw_53_inner: Vec<u8>) {
        self.data_objects.insert(PRINTED_INFO_OBJ, raw_53_inner);
    }

    pub fn get_printed_info_raw_for_test(&self) -> Option<&[u8]> {
        self.data_objects.get(&PRINTED_INFO_OBJ).map(Vec::as_slice)
    }

    pub fn seed_gzip_cert_for_test(&mut self, slot: PivSlot, cert_der: &[u8]) {
        use std::io::Write;
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(cert_der).unwrap();
        let gz = enc.finish().unwrap();
        let mut obj = encode_tlv(0x70, &gz).unwrap();
        obj.extend_from_slice(&[0x71, 0x01, 0x01, 0xFE, 0x00]);
        self.data_objects.insert(slot.cert_object_id(), obj);
    }

    pub fn seed_foreign_corporate_cert(&mut self, slot: PivSlot) {
        let dummy_der = vec![0x30, 0x09, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0C, 0x02, b'I', b'T'];
        let mut obj = encode_tlv(0x70, &dummy_der).unwrap();
        obj.extend_from_slice(&[0x71, 0x01, 0x00, 0xFE, 0x00]);
        self.data_objects.insert(slot.cert_object_id(), obj);
    }

    fn gen_slot(&mut self, slot_byte: u8) -> Result<Vec<u8>, String> {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng)
            .map_err(|_| "mock P-256 keygen failed".to_owned())?;
        let kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng)
            .map_err(|_| "mock P-256 parse failed".to_owned())?;
        let pub_sec1 = kp.public_key().as_ref().to_vec();
        let scalar_d = extract_p256_scalar_from_pkcs8(pkcs8.as_ref())?;
        self.slots.insert(
            slot_byte,
            MockKeySlot {
                pkcs8_der: pkcs8.as_ref().to_vec(),
                pub_sec1: pub_sec1.clone(),
                scalar_d,
            },
        );
        Ok(pub_sec1)
    }

    pub fn public_key_sec1(&self, slot: PivSlot) -> Option<Vec<u8>> {
        self.slots.get(&slot.key_ref()).map(|s| s.pub_sec1.clone())
    }

    fn finish_response(&mut self, payload: Vec<u8>) -> Vec<u8> {
        if let Some(chunk_max) = self.max_response_chunk
            && chunk_max > 0
            && payload.len() > chunk_max
        {
            let mut out = payload[..chunk_max].to_vec();
            let rest = &payload[chunk_max..];
            self.pending_get_response = rest.to_vec();
            let next_sw2 = rest.len().min(chunk_max).min(255) as u8;
            out.extend_from_slice(&[0x61, next_sw2]);
            return out;
        }
        let mut out = payload;
        out.extend_from_slice(&[0x90, 0x00]);
        out
    }
}

impl PivCardTransport for MockPivCard {
    fn reader_name(&self) -> &str {
        &self.reader
    }

    fn atr_hex(&self) -> String {
        self.atr.clone()
    }

    fn sign_piv_message(&mut self, slot: PivSlot, message: &[u8]) -> Result<Vec<u8>, String> {
        if !self.piv_selected {
            return Err("PIV applet not selected".into());
        }
        if !self.pin_verified {
            return Err("PIV PIN not verified".into());
        }
        let ks = self
            .slots
            .get(&slot.key_ref())
            .ok_or_else(|| format!("slot {slot} has no generated key"))?;
        let rng = SystemRandom::new();
        let kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &ks.pkcs8_der, &rng)
            .map_err(|_| "mock EcdsaKeyPair load failed".to_owned())?;
        let sig = kp
            .sign(&rng, message)
            .map_err(|_| "mock ECDSA sign failed".to_owned())?;
        Ok(sig.as_ref().to_vec())
    }

    fn transmit_apdu(&mut self, apdu: &[u8]) -> Result<Vec<u8>, String> {
        if apdu.len() < 4 {
            return Ok(vec![0x67, 0x00]);
        }
        let cla = apdu[0];
        let ins = apdu[1];
        let p1 = apdu[2];
        let p2 = apdu[3];

        // Handle GET RESPONSE (`00 C0 00 00 Le`)
        if ins == 0xC0 {
            if self.pending_get_response.is_empty() {
                return Ok(vec![0x69, 0x85]);
            }
            let req_le = apdu.get(4).copied().unwrap_or(0);
            let max_take = if req_le == 0 { 256 } else { req_le as usize };
            let cap = self
                .max_response_chunk
                .map(|c| c.min(max_take))
                .unwrap_or(max_take)
                .min(self.pending_get_response.len());
            let mut chunk: Vec<u8> = self.pending_get_response.drain(..cap).collect();
            if self.pending_get_response.is_empty() {
                chunk.extend_from_slice(&[0x90, 0x00]);
            } else {
                let next_sw2 = self
                    .pending_get_response
                    .len()
                    .min(self.max_response_chunk.unwrap_or(255))
                    .min(255) as u8;
                chunk.extend_from_slice(&[0x61, next_sw2]);
            }
            return Ok(chunk);
        }

        let (data, has_trailing_le) = if apdu.len() == 4 {
            (&[][..], false)
        } else if apdu.len() == 5 {
            (&[][..], true)
        } else {
            let lc = apdu[4] as usize;
            if apdu.len() < 5 + lc || apdu.len() > 5 + lc + 1 {
                return Ok(vec![0x67, 0x00]);
            }
            (&apdu[5..5 + lc], apdu.len() == 5 + lc + 1)
        };

        if (cla & 0x10) != 0 {
            if has_trailing_le {
                return Ok(vec![0x67, 0x00]);
            }
            self.chained_buf.extend_from_slice(data);
            return Ok(vec![0x90, 0x00]);
        }

        if let Some(expected_le) = self.force_wrong_le_once.take() {
            let got_le = if has_trailing_le { apdu.last().copied() } else { None };
            if got_le != Some(expected_le) {
                self.force_wrong_le_once = Some(expected_le);
                // Clear trigger after firing once on mismatch so next retry checks exact Le
                self.force_wrong_le_once = None;
                return Ok(vec![0x6C, expected_le]);
            }
        }

        let full_data = if self.chained_buf.is_empty() {
            data.to_vec()
        } else {
            let mut combined = std::mem::take(&mut self.chained_buf);
            combined.extend_from_slice(data);
            combined
        };

        match ins {
            0xA4 => {
                if p1 == 0x04 && full_data == PIV_AID {
                    self.piv_selected = true;
                    Ok(vec![0x90, 0x00])
                } else {
                    Ok(vec![0x6A, 0x82])
                }
            }
            0x20 => {
                if !self.piv_selected || p2 != PIV_KEY_PIN {
                    return Ok(vec![0x6A, 0x88]);
                }
                if self.pin_retries == 0 {
                    return Ok(vec![0x69, 0x83]);
                }
                if full_data.is_empty() {
                    return Ok(vec![0x63, 0xC0 | (self.pin_retries & 0x0F)]);
                }
                let trimmed_len = full_data
                    .iter()
                    .rposition(|&b| b != 0xFF)
                    .map(|i| i + 1)
                    .unwrap_or(0);
                if &full_data[..trimmed_len] == self.pin.as_bytes() {
                    self.pin_retries = 3;
                    self.pin_verified = true;
                    Ok(vec![0x90, 0x00])
                } else {
                    self.pin_retries = self.pin_retries.saturating_sub(1);
                    self.pin_verified = false;
                    if self.pin_retries == 0 {
                        Ok(vec![0x69, 0x83])
                    } else {
                        Ok(vec![0x63, 0xC0 | (self.pin_retries & 0x0F)])
                    }
                }
            }
            0x47 => {
                if !self.piv_selected {
                    return Ok(vec![0x69, 0x85]);
                }
                if self.reject_vendor_policy_tags
                    && let Some(ac) = parse_ber_tlv_find(&full_data, 0xAC)
                    && (parse_ber_tlv_find(&ac, 0xAA).is_some()
                        || parse_ber_tlv_find(&ac, 0xAB).is_some())
                {
                    return Ok(vec![0x6A, 0x80]);
                }
                let pub_pt = self.gen_slot(p2)?;
                let inner = encode_tlv(0x86, &pub_pt)?;
                let mut outer = vec![0x7F, 0x49];
                crate::piv::apdu::push_der_len(&mut outer, inner.len())?;
                outer.extend_from_slice(&inner);
                Ok(self.finish_response(outer))
            }
            0xCB => {
                if !self.piv_selected {
                    return Ok(vec![0x69, 0x85]);
                }
                let Some(tag_bytes) = parse_ber_tlv_find(&full_data, 0x5C) else {
                    return Ok(vec![0x6A, 0x80]);
                };
                if tag_bytes.len() != 3 {
                    return Ok(vec![0x6A, 0x82]);
                }
                let obj_id = [tag_bytes[0], tag_bytes[1], tag_bytes[2]];
                if obj_id == PRINTED_INFO_OBJ && !self.pin_verified {
                    return Ok(vec![0x69, 0x82]);
                }
                match self.data_objects.get(&obj_id) {
                    Some(val) => {
                        let out = encode_tlv(0x53, val)?;
                        Ok(self.finish_response(out))
                    }
                    None => Ok(vec![0x6A, 0x82]),
                }
            }
            0xDB => {
                if !self.piv_selected {
                    return Ok(vec![0x69, 0x85]);
                }
                // Case 3 strictness: PUT DATA MUST NOT carry a trailing Le byte!
                if has_trailing_le {
                    return Ok(vec![0x67, 0x00]);
                }
                let Some(tag_bytes) = parse_ber_tlv_find(&full_data, 0x5C) else {
                    return Ok(vec![0x6A, 0x80]);
                };
                let Some(val_bytes) = parse_ber_tlv_find(&full_data, 0x53) else {
                    return Ok(vec![0x6A, 0x80]);
                };
                if tag_bytes.len() != 3 {
                    return Ok(vec![0x6A, 0x80]);
                }
                let obj_id = [tag_bytes[0], tag_bytes[1], tag_bytes[2]];
                if obj_id == PRINTED_INFO_OBJ && !self.pin_verified {
                    return Ok(vec![0x69, 0x82]);
                }
                self.data_objects.insert(obj_id, val_bytes);
                Ok(vec![0x90, 0x00])
            }
            0x87 => {
                if !self.piv_selected {
                    return Ok(vec![0x69, 0x85]);
                }
                if p1 == PIV_ALG_3DES_ECB && p2 == PIV_KEY_MGMT {
                    let dyn_auth = parse_ber_tlv_find(&full_data, 0x7C).unwrap_or(full_data);
                    let Some(w_field) = parse_ber_tlv_find(&dyn_auth, 0x80) else {
                        return Ok(vec![0x6A, 0x80]);
                    };
                    if w_field.is_empty() {
                        // Step 1: Issue 8-byte encrypted witness
                        let mut w = [0u8; 8];
                        rand::RngCore::fill_bytes(&mut rand::rng(), &mut w);
                        self.pending_9b_witness = Some(w);
                        let enc_w = tdes_ecb_encrypt_block(&self.mgmt_key, &w);
                        let out = encode_tlv(0x7C, &encode_tlv(0x80, &enc_w)?)?;
                        return Ok(self.finish_response(out));
                    }
                    // Step 2: Verify decrypted witness (0x80) and encrypt challenge (0x81)
                    let Some(expected_w) = self.pending_9b_witness.take() else {
                        return Ok(vec![0x69, 0x85]);
                    };
                    if w_field.len() != 8 || w_field.ct_eq(&expected_w).unwrap_u8() != 1 {
                        self.mgmt_authenticated = false;
                        return Ok(vec![0x69, 0x82]);
                    }
                    let Some(chal) = parse_ber_tlv_find(&dyn_auth, 0x81) else {
                        return Ok(vec![0x6A, 0x80]);
                    };
                    if chal.len() != 8 {
                        return Ok(vec![0x6A, 0x80]);
                    }
                    self.mgmt_authenticated = true;
                    let c_block: [u8; 8] = chal.try_into().unwrap();
                    let enc_c = tdes_ecb_encrypt_block(&self.mgmt_key, &c_block);
                    let out = encode_tlv(0x7C, &encode_tlv(0x82, &enc_c)?)?;
                    return Ok(self.finish_response(out));
                }
                if p1 != PIV_ALG_ECC_P256 {
                    return Ok(vec![0x6A, 0x81]);
                }
                if !self.pin_verified {
                    return Ok(vec![0x69, 0x82]);
                }
                let Some(ks) = self.slots.get(&p2) else {
                    return Ok(vec![0x6A, 0x88]);
                };
                let dyn_auth = parse_ber_tlv_find(&full_data, 0x7C).unwrap_or(full_data);
                if let Some(peer_sec1) = parse_ber_tlv_find(&dyn_auth, 0x85) {
                    let shared = p256_ecdh_raw(&ks.scalar_d, &peer_sec1)
                        .map_err(|_| "mock P-256 ECDH failed".to_owned())?;
                    let out = encode_tlv(0x7C, &encode_tlv(0x82, &shared)?)?;
                    Ok(self.finish_response(out))
                } else if let Some(digest_bytes) = parse_ber_tlv_find(&dyn_auth, 0x81) {
                    let rng = SystemRandom::new();
                    let kp = EcdsaKeyPair::from_pkcs8(
                        &ECDSA_P256_SHA256_ASN1_SIGNING,
                        &ks.pkcs8_der,
                        &rng,
                    )
                    .map_err(|_| "mock EcdsaKeyPair load failed".to_owned())?;
                    let sig = kp
                        .sign(&rng, &digest_bytes)
                        .map_err(|_| "mock ECDSA sign failed".to_owned())?;
                    let out = encode_tlv(0x7C, &encode_tlv(0x82, sig.as_ref())?)?;
                    Ok(self.finish_response(out))
                } else {
                    Ok(vec![0x6A, 0x80])
                }
            }
            _ => Ok(vec![0x6D, 0x00]),
        }
    }
}

fn extract_p256_scalar_from_pkcs8(pkcs8: &[u8]) -> Result<[u8; 32], String> {
    // Locate ECPrivateKey OCTET STRING (0x04, 0x20, <32B scalar>) inside PKCS#8 DER
    let mut i = 0usize;
    while i + 34 <= pkcs8.len() {
        if pkcs8[i] == 0x04 && pkcs8[i + 1] == 0x20 {
            let candidate = &pkcs8[i + 2..i + 34];
            if candidate.iter().any(|&b| b != 0) {
                let mut out = [0u8; 32];
                out.copy_from_slice(candidate);
                return Ok(out);
            }
        }
        i += 1;
    }
    let _ = parse_tlv_len(pkcs8, 1);
    Err("failed to extract P-256 private scalar from PKCS#8".into())
}

// ============================================================================
// Mock-Only Pure-Rust P-256 ECDH (`[u64; 4]` Montgomery/Jacobian, matches ring::agreement)
// ============================================================================

// p = 2^256 - 2^224 + 2^192 + 2^96 - 1
const P256_P: [u64; 4] = [
    0xFFFF_FFFF_FFFF_FFFF,
    0x0000_0000_FFFF_FFFF,
    0x0000_0000_0000_0000,
    0xFFFF_FFFF_0000_0001,
];

fn fe_from_be(bytes: &[u8; 32]) -> [u64; 4] {
    let mut out = [0u64; 4];
    for (i, slot) in out.iter_mut().enumerate() {
        let start = (3 - i) * 8;
        *slot = u64::from_be_bytes(bytes[start..start + 8].try_into().unwrap());
    }
    out
}

fn fe_to_be(a: &[u64; 4]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (i, limb) in a.iter().enumerate() {
        let start = (3 - i) * 8;
        out[start..start + 8].copy_from_slice(&limb.to_be_bytes());
    }
    out
}

fn fe_cmp(a: &[u64; 4], b: &[u64; 4]) -> std::cmp::Ordering {
    for i in (0..4).rev() {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    std::cmp::Ordering::Equal
}

fn fe_add_raw(a: &[u64; 4], b: &[u64; 4]) -> ([u64; 4], u64) {
    let mut r = [0u64; 4];
    let mut carry = 0u128;
    for i in 0..4 {
        let s = (a[i] as u128) + (b[i] as u128) + carry;
        r[i] = s as u64;
        carry = s >> 64;
    }
    (r, carry as u64)
}

fn fe_sub_raw(a: &[u64; 4], b: &[u64; 4]) -> ([u64; 4], u64) {
    let mut r = [0u64; 4];
    let mut borrow = 0u128;
    for i in 0..4 {
        let ai = a[i] as u128;
        let bi = (b[i] as u128) + borrow;
        if ai >= bi {
            r[i] = (ai - bi) as u64;
            borrow = 0;
        } else {
            r[i] = ((1u128 << 64) + ai - bi) as u64;
            borrow = 1;
        }
    }
    (r, borrow as u64)
}

fn fe_add(a: &[u64; 4], b: &[u64; 4]) -> [u64; 4] {
    let (s, c) = fe_add_raw(a, b);
    if c != 0 || fe_cmp(&s, &P256_P) != std::cmp::Ordering::Less {
        fe_sub_raw(&s, &P256_P).0
    } else {
        s
    }
}

fn fe_sub(a: &[u64; 4], b: &[u64; 4]) -> [u64; 4] {
    let (d, borrow) = fe_sub_raw(a, b);
    if borrow != 0 {
        fe_add_raw(&d, &P256_P).0
    } else {
        d
    }
}

fn fe_mul(a: &[u64; 4], b: &[u64; 4]) -> [u64; 4] {
    let mut t = [0u64; 8];
    for i in 0..4 {
        let mut carry = 0u128;
        for j in 0..4 {
            let prod = (a[i] as u128) * (b[j] as u128) + (t[i + j] as u128) + carry;
            t[i + j] = prod as u64;
            carry = prod >> 64;
        }
        t[i + 4] = carry as u64;
    }
    fe_reduce_512(&t)
}

fn fe_sqr(a: &[u64; 4]) -> [u64; 4] {
    fe_mul(a, a)
}

fn fe_reduce_512(t: &[u64; 8]) -> [u64; 4] {
    // NIST P-256 Solinas reduction using 32-bit limbs
    let mut c = [0i64; 16];
    for i in 0..8 {
        c[2 * i] = (t[i] & 0xFFFF_FFFF) as i64;
        c[2 * i + 1] = (t[i] >> 32) as i64;
    }
    let s1: [i64; 8] = [c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]];
    let s2: [i64; 8] = [0, 0, 0, c[11], c[12], c[13], c[14], c[15]];
    let s3: [i64; 8] = [0, 0, 0, c[12], c[13], c[14], c[15], 0];
    let s4: [i64; 8] = [c[8], c[9], c[10], 0, 0, 0, c[14], c[15]];
    let s5: [i64; 8] = [c[9], c[10], c[11], c[13], c[14], c[15], c[13], c[8]];
    let s6: [i64; 8] = [c[11], c[12], c[13], 0, 0, 0, c[8], c[10]];
    let s7: [i64; 8] = [c[12], c[13], c[14], c[15], 0, 0, c[9], c[11]];
    let s8: [i64; 8] = [c[13], c[14], c[15], c[8], c[9], c[10], 0, c[12]];
    let s9: [i64; 8] = [c[14], c[15], 0, c[9], c[10], c[11], 0, c[13]];

    let mut acc = [0i128; 9];
    for i in 0..8 {
        acc[i] = (s1[i] as i128)
            + 2 * (s2[i] as i128)
            + 2 * (s3[i] as i128)
            + (s4[i] as i128)
            + (s5[i] as i128)
            - (s6[i] as i128)
            - (s7[i] as i128)
            - (s8[i] as i128)
            - (s9[i] as i128);
    }
    for i in 0..8 {
        let carry = acc[i].div_euclid(1i128 << 32);
        acc[i] = acc[i].rem_euclid(1i128 << 32);
        acc[i + 1] += carry;
    }
    let mut r = [0u64; 4];
    for i in 0..4 {
        r[i] = (acc[2 * i] as u64) | ((acc[2 * i + 1] as u64) << 32);
    }
    let top = acc[8];
    if top > 0 {
        for _ in 0..top {
            r = fe_sub_raw(&r, &P256_P).0;
        }
    } else if top < 0 {
        for _ in 0..(-top) {
            r = fe_add_raw(&r, &P256_P).0;
        }
    }
    while fe_cmp(&r, &P256_P) != std::cmp::Ordering::Less {
        r = fe_sub_raw(&r, &P256_P).0;
    }
    r
}

fn fe_inv(a: &[u64; 4]) -> [u64; 4] {
    // a^(p-2) mod p via binary square-and-multiply
    let p_minus_2: [u64; 4] = [
        P256_P[0] - 2,
        P256_P[1],
        P256_P[2],
        P256_P[3],
    ];
    let mut res = [1u64, 0, 0, 0];
    let mut base = *a;
    for limb in p_minus_2 {
        for bit in 0..64 {
            if (limb >> bit) & 1 == 1 {
                res = fe_mul(&res, &base);
            }
            base = fe_sqr(&base);
        }
    }
    res
}

#[derive(Clone, Copy)]
struct JacPoint {
    x: [u64; 4],
    y: [u64; 4],
    z: [u64; 4],
}

fn jac_is_inf(p: &JacPoint) -> bool {
    p.z == [0, 0, 0, 0]
}

fn jac_double(p: &JacPoint) -> JacPoint {
    if jac_is_inf(p) || p.y == [0, 0, 0, 0] {
        return JacPoint {
            x: [0; 4],
            y: [1, 0, 0, 0],
            z: [0; 4],
        };
    }
    let zz = fe_sqr(&p.z);
    let m1 = fe_sub(&p.x, &zz);
    let m2 = fe_add(&p.x, &zz);
    let m_tmp = fe_mul(&m1, &m2);
    let m = fe_add(&fe_add(&m_tmp, &m_tmp), &m_tmp); // 3*(x^2 - z^4) since a = -3
    let y2 = fe_sqr(&p.y);
    let xy2 = fe_mul(&p.x, &y2);
    let s = fe_add(&fe_add(&xy2, &xy2), &fe_add(&xy2, &xy2)); // 4*x*y^2
    let x3 = fe_sub(&fe_sqr(&m), &fe_add(&s, &s));
    let y4 = fe_sqr(&y2);
    let y4_8 = {
        let t2 = fe_add(&y4, &y4);
        let t4 = fe_add(&t2, &t2);
        fe_add(&t4, &t4)
    };
    let y3 = fe_sub(&fe_mul(&m, &fe_sub(&s, &x3)), &y4_8);
    let yz = fe_mul(&p.y, &p.z);
    let z3 = fe_add(&yz, &yz);
    JacPoint { x: x3, y: y3, z: z3 }
}

fn jac_add_affine(p: &JacPoint, qx: &[u64; 4], qy: &[u64; 4]) -> JacPoint {
    if jac_is_inf(p) {
        return JacPoint {
            x: *qx,
            y: *qy,
            z: [1, 0, 0, 0],
        };
    }
    let z1z1 = fe_sqr(&p.z);
    let u2 = fe_mul(qx, &z1z1);
    let s2 = fe_mul(qy, &fe_mul(&p.z, &z1z1));
    let h = fe_sub(&u2, &p.x);
    let r = fe_sub(&s2, &p.y);
    if h == [0; 4] {
        if r == [0; 4] {
            return jac_double(p);
        }
        return JacPoint {
            x: [0; 4],
            y: [1, 0, 0, 0],
            z: [0; 4],
        };
    }
    let hh = fe_sqr(&h);
    let hhh = fe_mul(&h, &hh);
    let v = fe_mul(&p.x, &hh);
    let x3 = fe_sub(&fe_sub(&fe_sqr(&r), &hhh), &fe_add(&v, &v));
    let y3 = fe_sub(&fe_mul(&r, &fe_sub(&v, &x3)), &fe_mul(&p.y, &hhh));
    let z3 = fe_mul(&p.z, &h);
    JacPoint { x: x3, y: y3, z: z3 }
}

fn p256_ecdh_raw(scalar_d: &[u8; 32], peer_sec1: &[u8]) -> Result<[u8; 32], String> {
    if peer_sec1.len() != 65 || peer_sec1[0] != 0x04 {
        return Err("invalid SEC1 uncompressed P-256 point".into());
    }
    let qx = fe_from_be(peer_sec1[1..33].try_into().unwrap());
    let qy = fe_from_be(peer_sec1[33..65].try_into().unwrap());
    let d_limbs = fe_from_be(scalar_d);
    let mut acc = JacPoint {
        x: [0; 4],
        y: [1, 0, 0, 0],
        z: [0; 4],
    };
    for limb_idx in (0..4).rev() {
        for bit in (0..64).rev() {
            acc = jac_double(&acc);
            if ((d_limbs[limb_idx] >> bit) & 1) == 1 {
                acc = jac_add_affine(&acc, &qx, &qy);
            }
        }
    }
    if jac_is_inf(&acc) {
        return Err("ECDH resulted in point at infinity".into());
    }
    let z_inv = fe_inv(&acc.z);
    let z_inv2 = fe_sqr(&z_inv);
    let x_aff = fe_mul(&acc.x, &z_inv2);
    Ok(fe_to_be(&x_aff))
}
}

#[cfg(any(test, feature = "piv-mock"))]
pub use mock_piv::MockPivCard;
