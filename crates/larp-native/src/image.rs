//! PE32+ image verification, import-binding checks, and passive DLL auditing.
//!
//! Designed to identify LarpCity's mapped `larp-image-<hash>.dll` module for GTA VI 1.0.2.1
//! and fail closed on any unknown build, signature mismatch, or unbound import table.

use std::ptr::NonNull;

use crate::hook::{classify_site, OwnedDetourHeader, SiteState};
use crate::profile;

const IMAGE_DOS_SIGNATURE: u16 = 0x5A4D; // "MZ"
const IMAGE_NT_SIGNATURE: u32 = 0x0000_4550; // "PE\0\0"
const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
const IMAGE_NT_OPTIONAL_HDR64_MAGIC: u16 = 0x020B;
const IMAGE_FILE_DLL: u16 = 0x2000;
const IMAGE_ORDINAL_FLAG64: u64 = 1u64 << 63;

/// Errors returned while locating or verifying the mapped game image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeError {
    ModuleNotFound,
    InvalidDosHeader,
    InvalidNtHeader,
    UnsupportedArchitecture,
    TimestampMismatch { expected: u32, actual: u32 },
    SizeOfImageMismatch { expected: u32, actual: u32 },
    RvaOutOfBounds { rva: u32, len: usize, image_size: usize },
    SignatureMismatch { rva: u32 },
    ImportsNotBound,
    NullBase,
}

impl ProbeError {
    /// Returns `true` when the error is transient during early LARP startup (before the
    /// prepared title image is mapped or before LARP finishes binding its imports).
    pub const fn is_transient(&self) -> bool {
        matches!(self, Self::ModuleNotFound | Self::ImportsNotBound)
    }
}

/// Errors returned by [`audit_pe_dll`] when inspecting a compiled Windows mod DLL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeAuditError {
    InvalidPe(ProbeError),
    NotADll,
    MissingEntryPoint,
    ForbiddenImport(String),
}

/// Parsed subset of PE32+ headers required to verify a mapped image or DLL on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeHeaderInfo {
    pub timestamp: u32,
    pub size_of_image: u32,
    pub entry_point_rva: u32,
    pub is_dll: bool,
    pub import_dir_rva: u32,
    pub import_dir_size: u32,
    pub sections: Vec<PeSection>,
}

/// Minimal PE section descriptor used to translate RVAs to file offsets when auditing
/// unmapped DLL files on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeSection {
    pub virtual_address: u32,
    pub virtual_size: u32,
    pub raw_offset: u32,
    pub raw_size: u32,
}

/// Audit summary produced by [`audit_pe_dll`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeDllAudit {
    pub entry_point_rva: u32,
    pub imported_dlls: Vec<String>,
}

/// Expected identity of a supported game executable build.
#[derive(Debug, Clone, Copy)]
pub struct BuildProfile<'a> {
    pub expected_module_name: &'a str,
    pub timestamp: u32,
    pub size_of_image: u32,
    pub required_signature: Option<(u32, &'a [u8])>,
}

impl BuildProfile<'static> {
    /// Pinned build profile for locally audited GTA VI 1.0.2.1 (`game_scarlett_master.exe`).
    pub const GTA6_1_0_2_1: Self = Self {
        expected_module_name: profile::EXPECTED_LARP_IMAGE_NAME,
        timestamp: profile::EXPECTED_PE_TIMESTAMP,
        size_of_image: profile::EXPECTED_PE_SIZE_OF_IMAGE,
        required_signature: Some((
            profile::RVA_SCRIPT_TICK,
            &profile::EXPECTED_SCRIPT_TICK_PROLOGUE,
        )),
    };
}

/// Handle to a verified, mapped GTA VI 1.0.2.1 game image.
#[derive(Debug, Clone)]
pub struct GameImage {
    base: NonNull<u8>,
    size_of_image: usize,
    timestamp: u32,
    module_name: String,
}

// SAFETY: `GameImage` only stores the immutable base address and metadata of a mapped PE
// image that remains resident for the lifetime of the game process.
unsafe impl Send for GameImage {}
unsafe impl Sync for GameImage {}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64_le(bytes: &[u8], off: usize) -> Option<u64> {
    let slice = bytes.get(off..off + 8)?;
    Some(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn read_cstr(bytes: &[u8], start: usize, max_len: usize) -> Option<&str> {
    let tail = bytes.get(start..)?;
    let limit = tail.len().min(max_len);
    let nul = tail[..limit].iter().position(|&b| b == 0)?;
    std::str::from_utf8(&tail[..nul]).ok()
}

/// Parses PE32+ headers from either a mapped image in memory or a PE file on disk.
pub fn parse_pe_headers(bytes: &[u8]) -> Result<PeHeaderInfo, ProbeError> {
    if bytes.len() < 0x40 {
        return Err(ProbeError::InvalidDosHeader);
    }
    let dos_magic = read_u16_le(bytes, 0).ok_or(ProbeError::InvalidDosHeader)?;
    if dos_magic != IMAGE_DOS_SIGNATURE {
        return Err(ProbeError::InvalidDosHeader);
    }
    let pe_off = read_u32_le(bytes, 0x3C).ok_or(ProbeError::InvalidDosHeader)? as usize;
    if pe_off.checked_add(24).is_none_or(|end| end > bytes.len()) {
        return Err(ProbeError::InvalidNtHeader);
    }
    let nt_sig = read_u32_le(bytes, pe_off).ok_or(ProbeError::InvalidNtHeader)?;
    if nt_sig != IMAGE_NT_SIGNATURE {
        return Err(ProbeError::InvalidNtHeader);
    }

    let machine = read_u16_le(bytes, pe_off + 4).ok_or(ProbeError::InvalidNtHeader)?;
    let num_sections = read_u16_le(bytes, pe_off + 6).ok_or(ProbeError::InvalidNtHeader)? as usize;
    let timestamp = read_u32_le(bytes, pe_off + 8).ok_or(ProbeError::InvalidNtHeader)?;
    let opt_size = read_u16_le(bytes, pe_off + 20).ok_or(ProbeError::InvalidNtHeader)? as usize;
    let characteristics = read_u16_le(bytes, pe_off + 22).ok_or(ProbeError::InvalidNtHeader)?;

    if machine != IMAGE_FILE_MACHINE_AMD64 {
        return Err(ProbeError::UnsupportedArchitecture);
    }

    let opt_off = pe_off + 24;
    // PE32+ optional header up to DataDirectory[1] requires at least 128 bytes.
    if opt_size < 112 || opt_off.checked_add(opt_size).is_none_or(|end| end > bytes.len()) {
        return Err(ProbeError::InvalidNtHeader);
    }

    let opt_magic = read_u16_le(bytes, opt_off).ok_or(ProbeError::InvalidNtHeader)?;
    if opt_magic != IMAGE_NT_OPTIONAL_HDR64_MAGIC {
        return Err(ProbeError::UnsupportedArchitecture);
    }

    let entry_point_rva = read_u32_le(bytes, opt_off + 16).ok_or(ProbeError::InvalidNtHeader)?;
    let size_of_image = read_u32_le(bytes, opt_off + 56).ok_or(ProbeError::InvalidNtHeader)?;
    let num_rva_and_sizes = read_u32_le(bytes, opt_off + 108).ok_or(ProbeError::InvalidNtHeader)?;

    let (import_dir_rva, import_dir_size) = if num_rva_and_sizes > 1 && opt_size >= 128 {
        (
            read_u32_le(bytes, opt_off + 120).unwrap_or(0),
            read_u32_le(bytes, opt_off + 124).unwrap_or(0),
        )
    } else {
        (0, 0)
    };

    let mut sections = Vec::with_capacity(num_sections.min(128));
    let sec_table = opt_off + opt_size;
    for i in 0..num_sections.min(128) {
        let off = sec_table.saturating_add(i * 40);
        if off.checked_add(40).is_none_or(|end| end > bytes.len()) {
            break;
        }
        sections.push(PeSection {
            virtual_size: read_u32_le(bytes, off + 8).unwrap_or(0),
            virtual_address: read_u32_le(bytes, off + 12).unwrap_or(0),
            raw_size: read_u32_le(bytes, off + 16).unwrap_or(0),
            raw_offset: read_u32_le(bytes, off + 20).unwrap_or(0),
        });
    }

    Ok(PeHeaderInfo {
        timestamp,
        size_of_image,
        entry_point_rva,
        is_dll: (characteristics & IMAGE_FILE_DLL) != 0,
        import_dir_rva,
        import_dir_size,
        sections,
    })
}

fn rva_to_file_offset(sections: &[PeSection], rva: u32) -> Option<usize> {
    for sec in sections {
        let span = sec.virtual_size.max(sec.raw_size);
        if rva >= sec.virtual_address && rva < sec.virtual_address.saturating_add(span) {
            let delta = rva - sec.virtual_address;
            if delta < sec.raw_size {
                return Some((sec.raw_offset + delta) as usize);
            }
        }
    }
    None
}

#[derive(Debug, Clone, Copy)]
struct ImportDescriptor {
    original_first_thunk: u32,
    name_rva: u32,
    first_thunk: u32,
}

impl ImportDescriptor {
    fn read(bytes: &[u8], off: usize) -> Option<Self> {
        Some(Self {
            original_first_thunk: read_u32_le(bytes, off)?,
            name_rva: read_u32_le(bytes, off + 12)?,
            first_thunk: read_u32_le(bytes, off + 16)?,
        })
    }

    fn plausible(&self, image_size: usize) -> bool {
        self.name_rva != 0
            && (self.name_rva as usize) < image_size
            && self.original_first_thunk != 0
            && (self.original_first_thunk as usize) < image_size
            && self.first_thunk != 0
            && (self.first_thunk as usize) < image_size
    }
}

/// Locates a named import inside a mapped PE image's import table, returning the bound IAT
/// target address if the slot differs from the ILT entry and passes `is_executable`.
///
/// Supports both standard PE import directories and LarpCity's prepared-image layout where
/// `DataDirectory[IMPORT].VirtualAddress` points at the empty terminator descriptor and the
/// actual descriptors sit immediately before it.
pub fn find_bound_import<F>(image: &[u8], symbol_name: &str, is_executable: &F) -> Option<u64>
where
    F: Fn(u64) -> bool,
{
    let info = parse_pe_headers(image).ok()?;
    let dir_rva = info.import_dir_rva as usize;
    if dir_rva == 0 || dir_rva.checked_add(20).is_none_or(|e| e > image.len()) {
        return None;
    }

    let first = ImportDescriptor::read(image, dir_rva)?;
    let scan_descriptor = |desc: ImportDescriptor| -> Option<u64> {
        let mut idx = 0usize;
        loop {
            let ilt_off = (desc.original_first_thunk as usize).checked_add(idx * 8)?;
            let iat_off = (desc.first_thunk as usize).checked_add(idx * 8)?;
            let ilt_val = read_u64_le(image, ilt_off)?;
            if ilt_val == 0 {
                return None;
            }
            if (ilt_val & IMAGE_ORDINAL_FLAG64) == 0 && (ilt_val as usize) + 2 < image.len() {
                if let Some(name) = read_cstr(image, (ilt_val as usize) + 2, 256) {
                    if name == symbol_name {
                        let iat_val = read_u64_le(image, iat_off)?;
                        if iat_val != ilt_val && is_executable(iat_val) {
                            return Some(iat_val);
                        }
                        return None;
                    }
                }
            }
            idx += 1;
            if idx > 8192 {
                return None;
            }
        }
    };

    if first.name_rva != 0 {
        let mut pos = dir_rva;
        for _ in 0..1024 {
            let desc = ImportDescriptor::read(image, pos)?;
            if !desc.plausible(image.len()) {
                break;
            }
            if let Some(addr) = scan_descriptor(desc) {
                return Some(addr);
            }
            pos = pos.checked_add(20)?;
        }
        None
    } else {
        // LarpCity layout: import directory points to empty terminator; scan backwards.
        let mut i = 1usize;
        while i <= 1024 && i * 20 <= dir_rva {
            let desc = ImportDescriptor::read(image, dir_rva - i * 20)?;
            if !desc.plausible(image.len()) {
                break;
            }
            if let Some(addr) = scan_descriptor(desc) {
                return Some(addr);
            }
            i += 1;
        }
        None
    }
}

/// Returns `true` if every symbol in `required_imports` is present in the mapped image's
/// import table and bound to an executable address.
pub fn are_imports_bound<F>(image: &[u8], required_imports: &[&str], is_executable: F) -> bool
where
    F: Fn(u64) -> bool,
{
    required_imports
        .iter()
        .all(|sym| find_bound_import(image, sym, &is_executable).is_some())
}

fn is_allowed_system_dll(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "kernel32.dll"
            | "ntdll.dll"
            | "user32.dll"
            | "gdi32.dll"
            | "advapi32.dll"
            | "msvcrt.dll"
            | "ucrtbase.dll"
            | "ws2_32.dll"
            | "shell32.dll"
            | "ole32.dll"
            | "psapi.dll"
            | "dbghelp.dll"
            | "bcrypt.dll"
            | "bcryptprimitives.dll"
            | "vcruntime140.dll"
            | "winmm.dll"
            | "xinput1_4.dll"
            | "xinput9_1_0.dll"
            | "kernelbase.dll"
            | "shlwapi.dll"
    ) || lower.starts_with("api-ms-win-")
        || lower.starts_with("ext-ms-win-")
}

/// Audits an unmapped PE32+ DLL file on disk to ensure it is a standard x86_64 Windows DLL
/// with a non-zero entry point and no forbidden runtime imports (such as VISE, VIper, or LARP).
pub fn audit_pe_dll(file_bytes: &[u8]) -> Result<PeDllAudit, PeAuditError> {
    let info = parse_pe_headers(file_bytes).map_err(PeAuditError::InvalidPe)?;
    if !info.is_dll {
        return Err(PeAuditError::NotADll);
    }
    if info.entry_point_rva == 0 {
        return Err(PeAuditError::MissingEntryPoint);
    }

    let mut imported_dlls = Vec::new();
    if info.import_dir_rva != 0 {
        if let Some(mut pos) = rva_to_file_offset(&info.sections, info.import_dir_rva) {
            for _ in 0..256 {
                let Some(desc) = ImportDescriptor::read(file_bytes, pos) else {
                    break;
                };
                if desc.name_rva == 0 {
                    break;
                }
                let Some(name_off) = rva_to_file_offset(&info.sections, desc.name_rva) else {
                    break;
                };
                let Some(dll_name) = read_cstr(file_bytes, name_off, 256) else {
                    break;
                };
                if !is_allowed_system_dll(dll_name) {
                    return Err(PeAuditError::ForbiddenImport(dll_name.to_string()));
                }
                imported_dlls.push(dll_name.to_string());
                pos += 20;
            }
        }
    }

    Ok(PeDllAudit {
        entry_point_rva: info.entry_point_rva,
        imported_dlls,
    })
}

impl GameImage {
    /// Validates a mapped PE image in memory against `profile`.
    ///
    /// On Windows, accepts either the stock prologue or a verified [`OwnedDetourHeader`]
    /// installed by an earlier sibling DLL at `profile.required_signature`.
    ///
    /// # Safety
    /// Caller must ensure `[base, base + len)` is readable for the duration of this call
    /// and remains mapped for the lifetime of the returned `GameImage`.
    pub unsafe fn from_memory_region(
        base: NonNull<u8>,
        len: usize,
        module_name: impl Into<String>,
        profile: &BuildProfile<'_>,
    ) -> Result<Self, ProbeError> {
        #[cfg(windows)]
        let reader = |entry: u64, rva: u32| crate::hook::win32::read_verified_detour_header(entry, rva);
        #[cfg(not(windows))]
        let reader = |_entry: u64, _rva: u32| None;

        // SAFETY: Upheld by caller contract.
        unsafe { Self::from_memory_region_with_header_reader(base, len, module_name, profile, reader) }
    }

    /// Validates a mapped PE image in memory against `profile`, using `read_header_at_entry`
    /// to recognize verified owned detours at `profile.required_signature` (so trailing
    /// standalone DLLs still validate cleanly after slot 0 patches `scrThread_interp`).
    ///
    /// # Safety
    /// Caller must ensure `[base, base + len)` is readable for the duration of this call
    /// and remains mapped for the lifetime of the returned `GameImage`.
    pub unsafe fn from_memory_region_with_header_reader<FRead>(
        base: NonNull<u8>,
        len: usize,
        module_name: impl Into<String>,
        profile: &BuildProfile<'_>,
        read_header_at_entry: FRead,
    ) -> Result<Self, ProbeError>
    where
        FRead: FnOnce(u64, u32) -> Option<OwnedDetourHeader>,
    {
        // SAFETY: Upheld by caller contract.
        let bytes = unsafe { std::slice::from_raw_parts(base.as_ptr(), len) };
        let headers = parse_pe_headers(bytes)?;
        if headers.timestamp != profile.timestamp {
            return Err(ProbeError::TimestampMismatch {
                expected: profile.timestamp,
                actual: headers.timestamp,
            });
        }
        if headers.size_of_image != profile.size_of_image {
            return Err(ProbeError::SizeOfImageMismatch {
                expected: profile.size_of_image,
                actual: headers.size_of_image,
            });
        }
        if (headers.size_of_image as usize) > len {
            return Err(ProbeError::SizeOfImageMismatch {
                expected: profile.size_of_image,
                actual: len as u32,
            });
        }

        let image = Self {
            base,
            size_of_image: headers.size_of_image as usize,
            timestamp: headers.timestamp,
            module_name: module_name.into(),
        };

        if let Some((rva, expected)) = profile.required_signature {
            image.check_stock_or_owned(rva, expected, |entry| read_header_at_entry(entry, rva))?;
        }

        Ok(image)
    }

    fn check_stock_or_owned<FRead>(
        &self,
        rva: u32,
        expected: &[u8],
        read_header_at_entry: FRead,
    ) -> Result<NonNull<u8>, ProbeError>
    where
        FRead: FnOnce(u64) -> Option<OwnedDetourHeader>,
    {
        let start = rva as usize;
        let end = start
            .checked_add(expected.len())
            .ok_or(ProbeError::RvaOutOfBounds {
                rva,
                len: expected.len(),
                image_size: self.size_of_image,
            })?;
        if end > self.size_of_image {
            return Err(ProbeError::RvaOutOfBounds {
                rva,
                len: expected.len(),
                image_size: self.size_of_image,
            });
        }
        // SAFETY: `self.base` points to a validated mapped image of `self.size_of_image` bytes.
        let actual = unsafe {
            std::slice::from_raw_parts(self.base.as_ptr().add(start), expected.len())
        };
        match classify_site(actual, expected, rva, read_header_at_entry) {
            SiteState::Stock | SiteState::Owned(_) => {
                // SAFETY: `start <= self.size_of_image` and `self.base` is non-null.
                Ok(unsafe { NonNull::new_unchecked(self.base.as_ptr().add(start)) })
            }
            SiteState::UnknownDetour => Err(ProbeError::SignatureMismatch { rva }),
        }
    }

    /// Locates and validates the live mapped GTA VI 1.0.2.1 image in the current process.
    ///
    /// On non-Windows hosts, always returns [`ProbeError::ModuleNotFound`].
    #[cfg(not(windows))]
    pub fn find() -> Result<Self, ProbeError> {
        Err(ProbeError::ModuleNotFound)
    }

    /// Locates and validates the live mapped GTA VI 1.0.2.1 image in the current process.
    #[cfg(windows)]
    pub fn find() -> Result<Self, ProbeError> {
        win32::find_gta6_image(&BuildProfile::GTA6_1_0_2_1)
    }

    /// Checks that `expected` bytes match the mapped image at `rva` and returns a non-null
    /// pointer to `base + rva`.
    pub fn check(&self, rva: u32, expected: &[u8]) -> Result<NonNull<u8>, ProbeError> {
        let start = rva as usize;
        let end = start
            .checked_add(expected.len())
            .ok_or(ProbeError::RvaOutOfBounds {
                rva,
                len: expected.len(),
                image_size: self.size_of_image,
            })?;
        if end > self.size_of_image {
            return Err(ProbeError::RvaOutOfBounds {
                rva,
                len: expected.len(),
                image_size: self.size_of_image,
            });
        }
        // SAFETY: `self.base` points to a validated mapped image of `self.size_of_image` bytes.
        let actual = unsafe {
            std::slice::from_raw_parts(self.base.as_ptr().add(start), expected.len())
        };
        if actual != expected {
            return Err(ProbeError::SignatureMismatch { rva });
        }
        // SAFETY: `start <= self.size_of_image` and `self.base` is non-null.
        let ptr = unsafe { NonNull::new_unchecked(self.base.as_ptr().add(start)) };
        Ok(ptr)
    }

    /// Returns the base address of the validated image.
    pub const fn base(&self) -> NonNull<u8> {
        self.base
    }

    /// Returns the PE `SizeOfImage` in bytes.
    pub const fn size_of_image(&self) -> usize {
        self.size_of_image
    }

    /// Returns the PE COFF `TimeDateStamp`.
    pub const fn timestamp(&self) -> u32 {
        self.timestamp
    }

    /// Returns the matched module filename.
    pub fn module_name(&self) -> &str {
        &self.module_name
    }

    /// Returns an immutable slice view of the validated mapped image.
    ///
    /// # Safety
    /// Caller must ensure no concurrent conflicting mutation occurs in the inspected range.
    pub unsafe fn as_bytes(&self) -> &[u8] {
        // SAFETY: `self.base` is valid for `self.size_of_image` bytes for the process lifetime.
        unsafe { std::slice::from_raw_parts(self.base.as_ptr(), self.size_of_image) }
    }
}

#[cfg(windows)]
mod win32 {
    use super::*;
    use std::ffi::c_void;

    const MEM_COMMIT: u32 = 0x1000;
    const PAGE_NOACCESS: u32 = 0x01;
    const PAGE_GUARD: u32 = 0x100;
    const PAGE_EXECUTE: u32 = 0x10;
    const PAGE_EXECUTE_READ: u32 = 0x20;
    const PAGE_EXECUTE_READWRITE: u32 = 0x40;
    const PAGE_EXECUTE_WRITECOPY: u32 = 0x80;

    #[repr(C)]
    struct MemoryBasicInformation {
        base_address: *mut c_void,
        allocation_base: *mut c_void,
        allocation_protect: u32,
        partition_id: u16,
        _pad: u16,
        region_size: usize,
        state: u32,
        protect: u32,
        type_: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
        fn VirtualQuery(
            address: *const c_void,
            buffer: *mut MemoryBasicInformation,
            length: usize,
        ) -> usize;
    }

    pub(super) fn is_executable_addr(addr: u64) -> bool {
        if addr == 0 {
            return false;
        }
        let mut info = MemoryBasicInformation {
            base_address: std::ptr::null_mut(),
            allocation_base: std::ptr::null_mut(),
            allocation_protect: 0,
            partition_id: 0,
            _pad: 0,
            region_size: 0,
            state: 0,
            protect: 0,
            type_: 0,
        };
        // SAFETY: `info` is a valid stack buffer of exact size.
        let queried = unsafe {
            VirtualQuery(
                addr as usize as *const c_void,
                &mut info,
                std::mem::size_of::<MemoryBasicInformation>(),
            )
        };
        if queried != std::mem::size_of::<MemoryBasicInformation>() {
            return false;
        }
        if info.state != MEM_COMMIT || (info.protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0 {
            return false;
        }
        matches!(
            info.protect & 0xFF,
            PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY
        )
    }

    pub(super) fn find_gta6_image(profile: &BuildProfile<'_>) -> Result<GameImage, ProbeError> {
        let wide: Vec<u16> = profile
            .expected_module_name
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: NUL-terminated UTF-16 module name.
        let handle = unsafe { GetModuleHandleW(wide.as_ptr()) };
        let Some(base) = NonNull::new(handle.cast::<u8>()) else {
            return Err(ProbeError::ModuleNotFound);
        };

        // First read just the PE header page (4096 bytes) to verify SizeOfImage safely.
        // SAFETY: A mapped module handle always has at least one readable header page.
        let header_slice = unsafe { std::slice::from_raw_parts(base.as_ptr(), 4096) };
        let headers = parse_pe_headers(header_slice)?;
        if headers.timestamp != profile.timestamp {
            return Err(ProbeError::TimestampMismatch {
                expected: profile.timestamp,
                actual: headers.timestamp,
            });
        }
        if headers.size_of_image != profile.size_of_image {
            return Err(ProbeError::SizeOfImageMismatch {
                expected: profile.size_of_image,
                actual: headers.size_of_image,
            });
        }

        // Wait until LARP has bound the title's core imports before validating or hooking.
        // SAFETY: `headers.size_of_image` matched the pinned PE image size.
        let full_image =
            unsafe { std::slice::from_raw_parts(base.as_ptr(), headers.size_of_image as usize) };
        if !are_imports_bound(
            full_image,
            &["LoadLibraryExA", "GetProcAddress"],
            is_executable_addr,
        ) {
            return Err(ProbeError::ImportsNotBound);
        }

        // Serialize signature validation against `install_or_chain_script_tick` so a sibling
        // DLL can never observe a half-written 19-byte detour patch at `RVA_SCRIPT_TICK`.
        let _install_guard = crate::hook::win32::acquire_install_mutex().ok();

        // SAFETY: Image base and size verified above.
        unsafe {
            GameImage::from_memory_region(
                base,
                headers.size_of_image as usize,
                profile.expected_module_name,
                profile,
            )
        }
    }
}
