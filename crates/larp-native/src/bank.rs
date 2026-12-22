//! Live BuckMe bank bridge for GTA VI 1.0.2.1 (strictly BuckMe Bank only — never touches wallet cash).
//!
//! Uses only the binary-verified RVAs and code-check prologues audited in `docs/abi-audit.md`
//! (studied from MIT-licensed `letilav0/VISE` `core/src/cash.cpp` and `ACDevkit/Kerosene`).
//! Any prologue mismatch fails closed so live bank memory is never touched on an unverified build.

use crate::image::GameImage;

pub const RVA_LOCAL_INVENTORY: u32 = 0x02ED_E700;
pub const RVA_ITEM_DEFINITION: u32 = 0x0333_8D40;
pub const RVA_FOR_EACH: u32 = 0x02EB_7360;
pub const RVA_FIND_FIRST: u32 = 0x02EB_7310;
pub const RVA_ITEM_LOOKUP: u32 = 0x02EB_6CA0;
pub const RVA_INVENTORY_READY: u32 = 0x0012_9270;
pub const RVA_INVENTORY_MANAGER: u32 = 0x0A92_2BD8;
pub const RVA_INVENTORY_BY_ID: u32 = 0x00B4_4D50;
pub const RVA_QUANTITY_SUM: u32 = 0x00B1_EF00;
pub const RVA_SCRIPT_MEMORY_CHECK: u32 = 0x03E8_9870;
pub const RVA_BANK_TOTAL: u32 = 0x00B7_C910;
pub const RVA_STASH_TOTAL: u32 = 0x00B7_C990;
pub const RVA_CASH_TOTAL: u32 = 0x00B7_C9E0;
pub const RVA_ALL_TOTAL: u32 = 0x00B7_CA30;
pub const RVA_HUD_WALLET_UPDATED: u32 = 0x00B7_CA60;
pub const RVA_CALLBACK_COPY: u32 = 0x008D_04C0;
pub const RVA_CALLBACK_DESTROY: u32 = 0x0000_4380;

// Verified 1.0.2.1 BuckMe bank credit transaction pipeline (MIT attribution: ACDevkit/Kerosene)
pub const RVA_BANK_NEW_TX: u32 = 0x02EC_2410;
pub const RVA_BANK_FIND_SLOTS: u32 = 0x008F_8C70;
pub const RVA_BANK_MAKE_CHANGE: u32 = 0x02EB_A520;
pub const RVA_BANK_ADD_CHANGE: u32 = 0x015A_4F20;
pub const RVA_BANK_FREE_CHANGE: u32 = 0x00BF_E920;
pub const RVA_BANK_COMMIT: u32 = 0x00DA_ABA0;
pub const RVA_BANK_FREE: u32 = 0x04D9_C130;
pub const RVA_NO_TX_ID: u32 = 0x0AB3_CD80;
pub const RVA_BANK_NO_ITEM_ID: u32 = 0x0ABB_6900;

// Verified UI field notification & lock for instant HUD bank display refresh
pub const RVA_HUD_LOCK: u32 = 0x0000_4B40;
pub const RVA_HUD_UNLOCK: u32 = 0x04D9_DAB0;
pub const RVA_HUD_LOCK_OBJECT: u32 = 0x0AAD_44E0;
pub const RVA_PHONE_FIELD_IMPL: u32 = 0x0151_7F10;

pub const CURRENCY_CASH: u32 = 0x7C40_7083;
pub const PATHSET_WALLET: u32 = 0x96F2_DE61;
pub const PATHSET_BANK: u32 = 0x545A_A73A;
pub const PATHSET_BANK_SECONDARY: u32 = 0x3CC9_BCDC;
pub const MAX_BALANCE: i64 = 2_147_483_647;

const CODE_CHECKS: &[(u32, &[u8])] = &[
    (RVA_LOCAL_INVENTORY, &[0x48, 0x8B, 0x05, 0x31, 0x87, 0xC7, 0x07, 0x48]),
    (RVA_ITEM_DEFINITION, &[0x56, 0x48, 0x8B, 0x05, 0x58, 0xE8, 0x87, 0x07]),
    (RVA_FOR_EACH, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC]),
    (RVA_FIND_FIRST, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x8B, 0x41, 0x08]),
    (RVA_ITEM_LOOKUP, &[0x56, 0x57, 0x66, 0x85, 0xD2, 0x74, 0x6D, 0x0F]),
    (RVA_INVENTORY_READY, &[0x48, 0x89, 0xD0, 0x48, 0x85, 0xD2, 0x74, 0x0A]),
    (RVA_INVENTORY_BY_ID, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48]),
    (RVA_QUANTITY_SUM, &[0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xA0]),
    (RVA_SCRIPT_MEMORY_CHECK, &[0x48, 0x2B, 0x0D]),
    (RVA_BANK_TOTAL, &[0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x05, 0x1D]),
    (RVA_STASH_TOTAL, &[0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x05, 0x9D]),
    (RVA_CASH_TOTAL, &[0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x05, 0x4D]),
    (RVA_ALL_TOTAL, &[0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x05, 0xFD]),
    (RVA_HUD_WALLET_UPDATED, &[0x48, 0x83, 0xEC, 0x48, 0x48, 0x8D, 0x44, 0x24]),
    (RVA_CALLBACK_COPY, &[0x48, 0x85, 0xC9, 0x74, 0x08, 0xC5, 0xF8, 0x10]),
    (RVA_CALLBACK_DESTROY, &[0xC3, 0xCC, 0xCC, 0xCC]),
    (RVA_BANK_NEW_TX, &[0x48, 0x83, 0xEC, 0x28, 0x89, 0xD0, 0x48, 0x8D]),
    (RVA_BANK_FIND_SLOTS, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57]),
    (RVA_BANK_MAKE_CHANGE, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53]),
    (RVA_BANK_ADD_CHANGE, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC]),
    (RVA_BANK_FREE_CHANGE, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48]),
    (RVA_BANK_COMMIT, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48]),
    (RVA_BANK_FREE, &[0xE9, 0x1B, 0x00, 0x00, 0x00, 0xCC, 0xCC, 0xCC]),
];

/// Applies a signed balance delta across BuckMe Bank's internal tiered stacks in memory,
/// returning the resulting clamped total (pure helper testable on Linux host).
pub fn apply_delta_to_stacks(stacks: &mut [i64], delta: i64, is_bank: bool) -> Option<u64> {
    if stacks.is_empty() {
        return None;
    }
    let mut total: i64 = 0;
    for q in stacks.iter_mut() {
        *q = (*q).clamp(0, MAX_BALANCE);
        total = total.saturating_add(*q).min(MAX_BALANCE);
    }
    let target = if delta >= 0 {
        total.saturating_add(delta).min(MAX_BALANCE)
    } else {
        let take = delta.unsigned_abs();
        if take > total as u64 {
            return None; // insufficient BuckMe Bank balance: never mutate partially
        }
        total - (take as i64)
    };
    let applied = target - total;
    if applied > 0 {
        let dst = if is_bank { stacks.len() - 1 } else { 0 };
        stacks[dst] = stacks[dst].saturating_add(applied).min(MAX_BALANCE);
    } else if applied < 0 {
        let mut remaining = -applied;
        for q in stacks.iter_mut().rev() {
            if remaining <= 0 {
                break;
            }
            let take = (*q).min(remaining);
            *q -= take;
            remaining -= take;
        }
    }
    let after: i64 = stacks
        .iter()
        .fold(0i64, |acc, &q| acc.saturating_add(q.clamp(0, MAX_BALANCE)).min(MAX_BALANCE));
    Some(after as u64)
}

/// Offsets in `mem` of 8-byte cells holding `(wallet, bank)`, skipping the first cell because the
/// money object's class pointer precedes its fields.
///
/// Memory must be checked for readability per region, not per cell: one `VirtualQuery` costs about
/// 1 us under Wine, so querying each of the 2 million cells froze the game for about 2 seconds.
#[cfg_attr(not(windows), allow(dead_code))]
fn money_cell_offsets(mem: &[u8], wallet: i32, bank: i32) -> impl Iterator<Item = usize> + '_ {
    let mut want = [0u8; 8];
    want[..4].copy_from_slice(&wallet.to_le_bytes());
    want[4..].copy_from_slice(&bank.to_le_bytes());
    mem.as_chunks::<8>()
        .0
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(move |(i, cell)| (*cell == want).then_some(i * 8))
}

/// Verified runtime handle to GTA VI 1.0.2.1's BuckMe bank functions.
#[derive(Clone, Copy)]
pub struct LiveBank {
    base: usize,
}

impl LiveBank {
    /// Verifies all 23 audited 1.0.2.1 BuckMe bank/inventory code checks on `image`.
    pub fn bind(image: &GameImage) -> Option<Self> {
        for &(rva, expected) in CODE_CHECKS {
            if image.check(rva, expected).is_err() {
                return None;
            }
        }
        Some(Self {
            base: image.base().as_ptr() as usize,
        })
    }

    /// Reads the live cash wallet total (`PATHSET_WALLET`) — diagnostic/HUD sync read-only.
    ///
    /// # Safety
    /// Must be called only inside a validated `scrThread_interp` script context on 1.0.2.1.
    #[cfg(windows)]
    pub unsafe fn read_wallet_balance(&self) -> Option<u64> {
        use std::ffi::c_void;
        let local_inv: unsafe extern "C" fn() -> *mut c_void =
            unsafe { std::mem::transmute(self.base + RVA_LOCAL_INVENTORY as usize) };
        let qty_sum: unsafe extern "C" fn(*mut c_void, u32, u32) -> i64 =
            unsafe { std::mem::transmute(self.base + RVA_QUANTITY_SUM as usize) };
        let inv = unsafe { local_inv() };
        if inv.is_null() {
            return None;
        }
        let cash = unsafe { qty_sum(inv, CURRENCY_CASH, PATHSET_WALLET) };
        (cash >= 0).then_some(cash as u64)
    }

    /// Non-Windows stub.
    ///
    /// # Safety
    /// No-op on non-Windows targets.
    #[cfg(not(windows))]
    pub unsafe fn read_wallet_balance(&self) -> Option<u64> {
        let _ = self.base;
        None
    }

    /// Reads the live BuckMe Bank balance (`PATHSET_BANK` + `PATHSET_BANK_SECONDARY`,
    /// strictly excluding wallet cash).
    ///
    /// # Safety
    /// Must be called only inside a validated `scrThread_interp` script context on the verified
    /// GTA VI 1.0.2.1 build.
    #[cfg(windows)]
    pub unsafe fn read_bank_balance(&self) -> Option<u64> {
        use std::ffi::c_void;
        let local_inv: unsafe extern "C" fn() -> *mut c_void =
            unsafe { std::mem::transmute(self.base + RVA_LOCAL_INVENTORY as usize) };
        let qty_sum: unsafe extern "C" fn(*mut c_void, u32, u32) -> i64 =
            unsafe { std::mem::transmute(self.base + RVA_QUANTITY_SUM as usize) };

        let inv = unsafe { local_inv() };
        if inv.is_null() {
            return None;
        }
        let primary = unsafe { qty_sum(inv, CURRENCY_CASH, PATHSET_BANK) };
        let secondary = unsafe { qty_sum(inv, CURRENCY_CASH, PATHSET_BANK_SECONDARY) };
        if primary < 0 || secondary < 0 {
            return None;
        }
        primary.checked_add(secondary).map(|v| v as u64)
    }

    /// Non-Windows stub.
    ///
    /// # Safety
    /// No-op on non-Windows targets.
    #[cfg(not(windows))]
    pub unsafe fn read_bank_balance(&self) -> Option<u64> {
        let _ = self.base;
        None
    }

    /// Reads the live BuckMe Bank balance (alias kept for compatibility — strictly Bank only,
    /// never includes wallet cash).
    ///
    /// # Safety
    /// Must be called only inside a validated `scrThread_interp` script context on 1.0.2.1.
    pub unsafe fn read_total_money(&self) -> Option<u64> {
        unsafe { self.read_bank_balance() }
    }

    /// Applies a signed BuckMe Bank delta (negative = debit, positive = credit) strictly against
    /// BuckMe Bank (`PATHSET_BANK` / `PATHSET_BANK_SECONDARY` — NEVER touches wallet cash).
    ///
    /// Collects all internal BuckMe Bank tier stacks (with `InventoryManager::GetInventory`
    /// fallback), falls back to GTA VI's native bank credit transaction pipeline when crediting
    /// an empty `$0` BuckMe account, and refreshes both the native HUD broadcast and the live
    /// script-heap money display object.
    ///
    /// # Safety
    /// Must be called only inside a validated `scrThread_interp` script context on the verified
    /// GTA VI 1.0.2.1 build.
    #[cfg(windows)]
    pub unsafe fn apply_bank_delta(&self, delta: i64) -> Option<u64> {
        use std::ffi::c_void;

        const MAX_STACKS: usize = 16;

        #[repr(C)]
        struct InventoryItem {
            _pad: [u8; 0x18],
            quantity: i64,
        }

        type ItemLookupFn = unsafe extern "C" fn(*const c_void, u16, u32, u32) -> *mut c_void;

        #[repr(C)]
        struct StackCollector {
            item_lookup: ItemLookupFn,
            items: [*mut InventoryItem; MAX_STACKS],
            count: usize,
        }

        #[repr(C, align(16))]
        struct CollectContext {
            collector: *mut StackCollector,
            _pad: [u8; 0x48],
            callback: *mut c_void,
            copy: *mut c_void,
            destroy: *mut c_void,
            _pad_tail: u64,
        }

        unsafe extern "C" fn collect_bank_cb(
            payload: *mut c_void,
            element: *const c_void,
            variant: u32,
        ) -> u32 {
            if payload.is_null() || element.is_null() {
                return 1;
            }
            let collector_ptr = unsafe { *(payload as *const *mut StackCollector) };
            if collector_ptr.is_null() {
                return 1;
            }
            let collector = unsafe { &mut *collector_ptr };
            let list = unsafe {
                std::ptr::read_unaligned((element as *const u8).add(0x08) as *const *const c_void)
            };
            let count = unsafe {
                std::ptr::read_unaligned((element as *const u8).add(0x10) as *const u16)
            };
            let found = unsafe { (collector.item_lookup)(list, count, CURRENCY_CASH, variant) };
            if !found.is_null() && collector.count < MAX_STACKS {
                let item = found as *mut InventoryItem;
                let seen = collector.items[..collector.count].contains(&item);
                if !seen {
                    collector.items[collector.count] = item;
                    collector.count += 1;
                }
            }
            1
        }

        let wallet_before = unsafe { self.read_wallet_balance() }.unwrap_or(0) as i64;
        let bank_before = unsafe { self.read_bank_balance() }? as i64;
        if delta == 0 {
            return Some(bank_before as u64);
        }

        let local_inv: unsafe extern "C" fn() -> *mut c_void =
            unsafe { std::mem::transmute(self.base + RVA_LOCAL_INVENTORY as usize) };
        let inv_ready: unsafe extern "C" fn(u32, u64) -> u32 =
            unsafe { std::mem::transmute(self.base + RVA_INVENTORY_READY as usize) };
        let item_def: unsafe extern "C" fn(u32) -> *const c_void =
            unsafe { std::mem::transmute(self.base + RVA_ITEM_DEFINITION as usize) };
        let for_each: unsafe extern "C" fn(*mut c_void, *const c_void, *mut c_void) =
            unsafe { std::mem::transmute(self.base + RVA_FOR_EACH as usize) };
        let item_lookup: ItemLookupFn =
            unsafe { std::mem::transmute(self.base + RVA_ITEM_LOOKUP as usize) };
        let inv_by_id: unsafe extern "C" fn(*mut c_void, u32) -> *mut c_void =
            unsafe { std::mem::transmute(self.base + RVA_INVENTORY_BY_ID as usize) };

        let inv = unsafe { local_inv() };
        if inv.is_null() {
            return None;
        }
        let inv_id = unsafe { std::ptr::read_unaligned((inv as *const u8).add(0x0C) as *const u32) };
        let storage = unsafe { std::ptr::read_unaligned((inv as *const u8).add(0x10) as *const u64) };
        if unsafe { inv_ready(inv_id, storage) } == 0 {
            return None;
        }

        let mut collector = StackCollector {
            item_lookup,
            items: [std::ptr::null_mut(); MAX_STACKS],
            count: 0,
        };

        let walk_inv = |target_inv: *mut c_void, col: &mut StackCollector| {
            for pathset in [PATHSET_BANK, PATHSET_BANK_SECONDARY] {
                let def = unsafe { item_def(pathset) };
                if def.is_null() {
                    continue;
                }
                let mut ctx = CollectContext {
                    collector: col as *mut StackCollector,
                    _pad: [0; 0x48],
                    callback: collect_bank_cb as *mut c_void,
                    copy: (self.base + RVA_CALLBACK_COPY as usize) as *mut c_void,
                    destroy: (self.base + RVA_CALLBACK_DESTROY as usize) as *mut c_void,
                    _pad_tail: 0,
                };
                unsafe {
                    for_each(target_inv, def, (&mut ctx as *mut CollectContext).cast::<c_void>());
                }
            }
        };

        walk_inv(inv, &mut collector);

        // Fallback through InventoryManager::GetInventory(inv->vtable[1]()) if direct walk found 0 bank stacks.
        if collector.count == 0 {
            let mgr_ptr = (self.base + RVA_INVENTORY_MANAGER as usize) as *const *mut c_void;
            let mgr = unsafe { std::ptr::read_unaligned(mgr_ptr) };
            if !mgr.is_null() {
                let vtable = unsafe { std::ptr::read_unaligned(inv as *const *const *const c_void) };
                if !vtable.is_null() {
                    let get_id_fn = unsafe { std::ptr::read_unaligned(vtable.add(1)) };
                    if !get_id_fn.is_null() {
                        let get_id: unsafe extern "C" fn(*mut c_void) -> u32 =
                            unsafe { std::mem::transmute(get_id_fn) };
                        let resolved_id = unsafe { get_id(inv) };
                        let mgr_inv = unsafe { inv_by_id(mgr, resolved_id) };
                        if !mgr_inv.is_null() && mgr_inv != inv {
                            walk_inv(mgr_inv, &mut collector);
                        }
                    }
                }
            }
        }

        if collector.count == 0 {
            // Empty ($0) BuckMe account has no bank item stack yet — use GTA VI's native bank credit tx.
            if delta > 0 && unsafe { self.submit_bank_credit_tx(inv, delta) } {
                unsafe {
                    self.notify_hud_wallet_updated();
                    self.refresh_hud_money_object(wallet_before, bank_before);
                }
                let expected = bank_before.saturating_add(delta).min(MAX_BALANCE) as u64;
                return unsafe { self.read_bank_balance() }.or(Some(expected));
            }
            return None;
        }

        let mut quantities = [0i64; MAX_STACKS];
        for (quantity, &item) in quantities.iter_mut().zip(&collector.items[..collector.count]) {
            *quantity = unsafe { (*item).quantity };
        }
        let expected = apply_delta_to_stacks(&mut quantities[..collector.count], delta, true)?;
        for (&quantity, &item) in quantities.iter().zip(&collector.items[..collector.count]) {
            unsafe {
                (*item).quantity = quantity;
            }
        }

        unsafe {
            self.notify_hud_wallet_updated();
            self.refresh_hud_money_object(wallet_before, bank_before);
            // The money has moved: a failed re-read must not look like a refused payment.
            self.read_bank_balance().or(Some(expected))
        }
    }

    /// Non-Windows stub.
    ///
    /// # Safety
    /// No-op on non-Windows targets.
    #[cfg(not(windows))]
    pub unsafe fn apply_bank_delta(&self, _delta: i64) -> Option<u64> {
        None
    }

    /// Submits a native GTA VI 1.0.2.1 BuckMe bank credit transaction when the player's bank
    /// bucket has no existing `CURRENCY_CASH` stack yet (e.g. starting from `$0` in bank).
    #[cfg(windows)]
    unsafe fn submit_bank_credit_tx(&self, inv: *mut std::ffi::c_void, amount: i64) -> bool {
        use std::ffi::c_void;

        const PAY_CREDIT_REASON: u32 = 0xBC94_03C8;
        const BANK_SLOT_ENTRY_SIZE: usize = 0x38;

        #[repr(C)]
        struct BankSlotList {
            data: *mut u8,
            count: u32,
            capacity: u32,
            own: [u8; BANK_SLOT_ENTRY_SIZE * 4],
        }

        let query = unsafe { std::ptr::read_unaligned((inv as *const u8).add(0x198) as *const u64) };
        if query < 0x10000 {
            return false;
        }
        let item_def: unsafe extern "C" fn(u32) -> *const c_void =
            unsafe { std::mem::transmute(self.base + RVA_ITEM_DEFINITION as usize) };
        let bank_def = unsafe { item_def(PATHSET_BANK) };
        if bank_def.is_null() {
            return false;
        }

        let no_tx_id = unsafe {
            std::ptr::read_unaligned((self.base + RVA_NO_TX_ID as usize) as *const u32)
        };
        let bank_no_item_id = (self.base + RVA_BANK_NO_ITEM_ID as usize) as *const u8;

        let new_tx: unsafe extern "C" fn(u64, u32, u8, u32) -> u64 =
            unsafe { std::mem::transmute(self.base + RVA_BANK_NEW_TX as usize) };
        let find_slots: unsafe extern "C" fn(
            u64, u32, i64, *mut BankSlotList, *const c_void, *mut c_void,
        ) -> u8 = unsafe { std::mem::transmute(self.base + RVA_BANK_FIND_SLOTS as usize) };
        let make_change: unsafe extern "C" fn(
            *mut u8, u32, i64, *const u8, u32, u8, u32, *const u8, u64, u8,
        ) = unsafe { std::mem::transmute(self.base + RVA_BANK_MAKE_CHANGE as usize) };
        let add_change: unsafe extern "C" fn(u64, *mut u8, u8) =
            unsafe { std::mem::transmute(self.base + RVA_BANK_ADD_CHANGE as usize) };
        let free_change: unsafe extern "C" fn(*mut u8) =
            unsafe { std::mem::transmute(self.base + RVA_BANK_FREE_CHANGE as usize) };
        let commit_tx: unsafe extern "C" fn(u64, *mut u32, *mut u64) =
            unsafe { std::mem::transmute(self.base + RVA_BANK_COMMIT as usize) };
        let free_slots: unsafe extern "C" fn(*mut u8) =
            unsafe { std::mem::transmute(self.base + RVA_BANK_FREE as usize) };

        let mut tx = unsafe { new_tx(query, PAY_CREDIT_REASON, 0, 0) };
        if tx < 0x10000 {
            return false;
        }
        let mut slots = BankSlotList {
            data: std::ptr::null_mut(),
            count: 0,
            capacity: 4,
            own: [0u8; BANK_SLOT_ENTRY_SIZE * 4],
        };
        slots.data = slots.own.as_mut_ptr();
        let found = unsafe {
            find_slots(query, CURRENCY_CASH, amount.clamp(1, MAX_BALANCE), &mut slots, bank_def, std::ptr::null_mut())
        } != 0;

        if found && !slots.data.is_null() {
            let n = (slots.count as usize).min(64);
            for k in 0..n {
                let slot = unsafe { slots.data.add(k * BANK_SLOT_ENTRY_SIZE) };
                let key0 = unsafe { std::ptr::read_unaligned(slot as *const u64) };
                let key1 = unsafe { std::ptr::read_unaligned(slot.add(0x08) as *const u64) };
                let part = unsafe { std::ptr::read_unaligned(slot.add(0x20) as *const i64) };
                let slot_id = unsafe { std::ptr::read_unaligned(slot.add(0x30) as *const u32) };
                if slot_id == 0 || key0 == 0 || key1 == 0 || part <= 0 {
                    continue;
                }
                #[repr(C, align(16))]
                struct AlignedChange([u8; 0x200]);
                #[repr(C, align(16))]
                struct AlignedInstId([u8; 16]);
                let mut change = AlignedChange([0u8; 0x200]);
                let mut inst_id = AlignedInstId([0u8; 16]);
                unsafe {
                    std::ptr::copy_nonoverlapping(bank_no_item_id, inst_id.0.as_mut_ptr(), 16);
                    make_change(
                        change.0.as_mut_ptr(),
                        CURRENCY_CASH,
                        part,
                        slot,
                        slot_id,
                        0,
                        PAY_CREDIT_REASON,
                        inst_id.0.as_ptr(),
                        0,
                        1,
                    );
                    add_change(tx, change.0.as_mut_ptr(), 0);
                    free_change(change.0.as_mut_ptr());
                }
            }
        }

        let mut tx_id = no_tx_id;
        let change_count = unsafe { std::ptr::read_unaligned((tx + 0x16C) as *const u32) };
        if change_count != 0 {
            unsafe { commit_tx(query, &mut tx_id, &mut tx) };
        } else {
            let vtable = unsafe { std::ptr::read_unaligned(tx as *const *const *const c_void) };
            if !vtable.is_null() {
                let del_ptr = unsafe { std::ptr::read_unaligned(vtable.add(3)) };
                if !del_ptr.is_null() {
                    let del_tx: unsafe extern "C" fn(u64, u32) =
                        unsafe { std::mem::transmute(del_ptr) };
                    unsafe { del_tx(tx, 1) };
                }
            }
        }
        if !slots.data.is_null() && slots.data != slots.own.as_mut_ptr() {
            unsafe { free_slots(slots.data) };
        }
        tx_id != no_tx_id
    }

    #[cfg(windows)]
    unsafe fn notify_hud_wallet_updated(&self) {
        let get_cash: unsafe extern "C" fn() -> i64 =
            unsafe { std::mem::transmute(self.base + RVA_CASH_TOTAL as usize) };
        let get_bank: unsafe extern "C" fn() -> i64 =
            unsafe { std::mem::transmute(self.base + RVA_BANK_TOTAL as usize) };
        let get_stash: unsafe extern "C" fn() -> i64 =
            unsafe { std::mem::transmute(self.base + RVA_STASH_TOTAL as usize) };
        let get_all: unsafe extern "C" fn() -> i64 =
            unsafe { std::mem::transmute(self.base + RVA_ALL_TOTAL as usize) };
        let notify: unsafe extern "C" fn(i64, i64, i64, i64) =
            unsafe { std::mem::transmute(self.base + RVA_HUD_WALLET_UPDATED as usize) };
        unsafe {
            let cash = get_cash();
            let bank = get_bank();
            let stash = get_stash();
            let total = get_all();
            notify(total, cash, stash, bank);
        }
    }

    /// Updates GTA VI's script-heap HUD money display object (`money_class_type = 0x8DEBFB98`)
    /// so the top-right purple BuckMe balance updates immediately without waiting for a script poll.
    #[cfg(windows)]
    unsafe fn refresh_hud_money_object(&self, wallet_before: i64, bank_before: i64) {
        use std::ffi::c_void;
        use crate::hook::win32::{is_readable, readable_regions};

        const SCRIPT_MEM_SIZE: usize = 0x100_0000;
        const MONEY_CLASS_TYPE: u32 = 0x8DEB_FB98;

        let Some(bank_after) = (unsafe { self.read_bank_balance() }) else {
            return;
        };
        let bank_after = (bank_after as i64).clamp(0, MAX_BALANCE) as i32;
        let bank_before = bank_before.clamp(0, MAX_BALANCE) as i32;
        let wallet_i32 = wallet_before.clamp(0, MAX_BALANCE) as i32;
        if bank_after == bank_before {
            return;
        }

        let check_addr = self.base + RVA_SCRIPT_MEMORY_CHECK as usize;
        let disp = unsafe { std::ptr::read_unaligned((check_addr + 3) as *const i32) };
        let mem_ptr_addr = (check_addr as isize + 7 + disp as isize) as usize;
        if !is_readable(mem_ptr_addr, 8) {
            return;
        }
        let start = unsafe { std::ptr::read_unaligned(mem_ptr_addr as *const usize) };
        if start < 0x10000 {
            return;
        }

        let mut matched_field: usize = 0;
        for (region, len) in readable_regions(start, SCRIPT_MEM_SIZE) {
            // SAFETY: `region..region + len` was just reported committed and readable.
            let mem = unsafe { std::slice::from_raw_parts(region as *const u8, len) };
            for off in money_cell_offsets(mem, wallet_i32, bank_before) {
                let cell_addr = region + off;
                let klass = unsafe { std::ptr::read_unaligned((cell_addr - 8) as *const usize) };
                if klass >= 0x10000
                    && is_readable(klass + 0x18, 4)
                    && unsafe { std::ptr::read_unaligned((klass + 0x18) as *const u32) }
                        == MONEY_CLASS_TYPE
                {
                    if matched_field != 0 {
                        return; // ambiguous: do not write
                    }
                    matched_field = cell_addr + 4;
                }
            }
        }
        if matched_field == 0 {
            return;
        }
        unsafe {
            std::ptr::write_unaligned(matched_field as *mut i32, bank_after);
            let lock_obj = (self.base + RVA_HUD_LOCK_OBJECT as usize) as *mut c_void;
            let lock_fn: unsafe extern "C" fn(*mut c_void) =
                std::mem::transmute(self.base + RVA_HUD_LOCK as usize);
            let unlock_fn: unsafe extern "C" fn(*mut c_void) =
                std::mem::transmute(self.base + RVA_HUD_UNLOCK as usize);
            let notify_field: unsafe extern "C" fn(*mut c_void) =
                std::mem::transmute(self.base + RVA_PHONE_FIELD_IMPL as usize);
            lock_fn(lock_obj);
            notify_field(matched_field as *mut c_void);
            unlock_fn(lock_obj);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_cells_are_found_by_wallet_and_bank_on_eight_byte_steps() {
        let mut mem = vec![0u8; 64];
        let put = |mem: &mut Vec<u8>, at: usize, wallet: i32, bank: i32| {
            mem[at..at + 4].copy_from_slice(&wallet.to_le_bytes());
            mem[at + 4..at + 8].copy_from_slice(&bank.to_le_bytes());
        };
        put(&mut mem, 0, 70, 900); // no object header before it
        put(&mut mem, 16, 70, 900);
        put(&mut mem, 28, 70, 900); // misaligned
        put(&mut mem, 40, 70, 901);
        put(&mut mem, 56, 70, 900);
        assert_eq!(money_cell_offsets(&mem, 70, 900).collect::<Vec<_>>(), [16, 56]);
        assert_eq!(money_cell_offsets(&mem[..4], 70, 900).count(), 0);
    }

    #[test]
    fn stack_delta_math_prevents_overdraft_and_adds_to_top_bank_tier() {
        let mut bank = [15_000i64, 50_000i64];
        assert_eq!(apply_delta_to_stacks(&mut bank, -70_000, true), None);
        assert_eq!(bank, [15_000, 50_000]);

        assert_eq!(apply_delta_to_stacks(&mut bank, -20_000, true), Some(45_000));
        assert_eq!(bank, [15_000, 30_000]);

        assert_eq!(apply_delta_to_stacks(&mut bank, 1_000_000, true), Some(1_045_000));
        assert_eq!(bank, [15_000, 1_030_000]);
    }

    #[test]
    fn bank_only_grant_and_multi_tier_debit_spill_cleanly_without_partial_overdraft() {
        let mut bank = [8_905i64, 0i64];
        assert_eq!(apply_delta_to_stacks(&mut bank, 10_000, true), Some(18_905));
        assert_eq!(apply_delta_to_stacks(&mut bank, 50_000, true), Some(68_905));
        assert_eq!(apply_delta_to_stacks(&mut bank, 100_000, true), Some(168_905));
        assert_eq!(apply_delta_to_stacks(&mut bank, 1_000_000, true), Some(1_168_905));
        assert_eq!(bank, [8_905, 1_160_000]);

        // Buying a $1,165,000 item drains the upper bank tier first, then spills into tier 1.
        assert_eq!(apply_delta_to_stacks(&mut bank, -1_165_000, true), Some(3_905));
        assert_eq!(bank, [3_905, 0]);

        // Overdraft beyond remaining bank balance refuses without mutating.
        assert_eq!(apply_delta_to_stacks(&mut bank, -4_000, true), None);
        assert_eq!(bank, [3_905, 0]);
    }
}
