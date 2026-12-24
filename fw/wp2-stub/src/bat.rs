// Fixes stuck 100% Bluetooth battery reporting (BLE BAS 0x2A19 & HFP AT+BIEV=2,%u)
// and adds BLE BAS v1.1 Battery Level Status (0x2BED) for charging / full state reporting.

use core::ffi::c_void;
use core::mem::{offset_of, transmute};
use wp2_core::layout::{stub_ram, StubRam, STUB_RAM};

const GET_BATTERY_CAP: u32 = 0x101C_E6FD;
const GET_CHARGE_STATUS: u32 = 0x101C_E703; // prop 0: 1=discharge, 3=charging, 4=full
const GET_DC5V_STATUS: u32 = 0x101C_E70F;   // prop 4: 0=unplugged, 1=plugged
const BAS_BATTERY_LEVEL_ADDR: usize = 0x3800_2B4E;
const BT_GATT_NOTIFY: u32 = 0x101D_1AD7;
const BT_GATT_ATTR_READ: u32 = 0x101D_3FF3;
const STOCK_BAS_READ: u32 = 0x1017_207D;
const HFP_CTX_ADDR: usize = 0x3801_3A88;
const HFP_BATTERY_REPORT: u32 = 0x1015_D095;

// Stock Zephyr GATT read/write callbacks and UUID pointers (from 0x101FCE2C)
const READ_SERVICE: usize = 0x101D_3D55;
const READ_CHRC: usize = 0x101D_405B;
const READ_CCC: usize = 0x101D_3D27;
const WRITE_CCC: usize = 0x1016_B6B5;
const UUID_PRIMARY_SVC: usize = 0x3800_27EC;
const UUID_BAS_SVC: usize = 0x3800_27F0;
const UUID_GATT_CHRC: usize = 0x3800_27F4;
const CHRC_BLVL: usize = 0x3800_2058;
const UUID_BLVL: usize = 0x3800_27FC;
const UUID_GATT_CCC: usize = 0x3800_2800;
const CCC_BLVL: usize = 0x3800_2060;

#[repr(C)]
struct BtUuid16 {
    kind: u8, // 0 = BT_UUID_TYPE_16
    _pad: u8,
    val: u16,
}

#[repr(C)]
struct BtGattChrc {
    uuid: *const BtUuid16,
    value_handle: u16,
    properties: u8,
    _pad: u8,
}

unsafe impl Sync for BtGattChrc {}

#[repr(C)]
pub struct BtGattAttr {
    pub uuid: *const c_void,
    pub read: *const c_void,
    pub write: *const c_void,
    pub user_data: *const c_void,
    pub handle: u16,
    pub perm: u16,
}

unsafe impl Sync for BtGattAttr {}

static UUID_BAS_STATUS: BtUuid16 = BtUuid16 {
    kind: 0,
    _pad: 0,
    val: 0x2BED, // Battery Level Status (BAS v1.1)
};

static CHRC_BAS_STATUS: BtGattChrc = BtGattChrc {
    uuid: &UUID_BAS_STATUS as *const BtUuid16,
    value_handle: 0,
    properties: 0x12, // BT_GATT_CHRC_READ | BT_GATT_CHRC_NOTIFY
    _pad: 0,
};

const BAS_STATUS_CCC_ADDR: usize = (STUB_RAM as usize) + offset_of!(StubRam, bas_status_ccc);

/// Extended BLE Battery Service (0x180F) GATT table replacing stock 0x101FCE2C (4 -> 7 attrs).
/// Keeps 0x2A19 (Battery Level) with live read hook and adds 0x2BED (Battery Level Status) + CCCD.
pub static BAS_ATTRS: [BtGattAttr; 7] = [
    // [0] Primary Service 0x180F
    BtGattAttr {
        uuid: UUID_PRIMARY_SVC as *const c_void,
        read: READ_SERVICE as *const c_void,
        write: core::ptr::null(),
        user_data: UUID_BAS_SVC as *const c_void,
        handle: 0,
        perm: 1,
    },
    // [1] Characteristic Declaration: Battery Level (0x2A19)
    BtGattAttr {
        uuid: UUID_GATT_CHRC as *const c_void,
        read: READ_CHRC as *const c_void,
        write: core::ptr::null(),
        user_data: CHRC_BLVL as *const c_void,
        handle: 0,
        perm: 1,
    },
    // [2] Characteristic Value: Battery Level (0x2A19)
    BtGattAttr {
        uuid: UUID_BLVL as *const c_void,
        read: wp2_bas_read as *const c_void,
        write: core::ptr::null(),
        user_data: BAS_BATTERY_LEVEL_ADDR as *const c_void,
        handle: 0,
        perm: 1,
    },
    // [3] CCCD (0x2902) for 0x2A19
    BtGattAttr {
        uuid: UUID_GATT_CCC as *const c_void,
        read: READ_CCC as *const c_void,
        write: WRITE_CCC as *const c_void,
        user_data: CCC_BLVL as *const c_void,
        handle: 0,
        perm: 3,
    },
    // [4] Characteristic Declaration: Battery Level Status (0x2BED)
    BtGattAttr {
        uuid: UUID_GATT_CHRC as *const c_void,
        read: READ_CHRC as *const c_void,
        write: core::ptr::null(),
        user_data: &CHRC_BAS_STATUS as *const BtGattChrc as *const c_void,
        handle: 0,
        perm: 1,
    },
    // [5] Characteristic Value: Battery Level Status (0x2BED)
    BtGattAttr {
        uuid: &UUID_BAS_STATUS as *const BtUuid16 as *const c_void,
        read: wp2_bas_status_read as *const c_void,
        write: core::ptr::null(),
        user_data: core::ptr::null(),
        handle: 0,
        perm: 1,
    },
    // [6] CCCD (0x2902) for 0x2BED
    BtGattAttr {
        uuid: UUID_GATT_CCC as *const c_void,
        read: READ_CCC as *const c_void,
        write: WRITE_CCC as *const c_void,
        user_data: BAS_STATUS_CCC_ADDR as *const c_void,
        handle: 0,
        perm: 3,
    },
];

fn read_clamped_cap() -> (i32, u8, u8) {
    let get_cap: extern "C" fn() -> i32 = unsafe { transmute(GET_BATTERY_CAP as usize) };
    let cap = get_cap();
    let clamped = cap.clamp(0, 100) as u8;
    let prev = unsafe {
        let ptr = BAS_BATTERY_LEVEL_ADDR as *mut u8;
        let old = core::ptr::read_volatile(ptr);
        core::ptr::write_volatile(ptr, clamped);
        old
    };
    (cap, clamped, prev)
}

fn compute_power_state(pct: u8, dc5v: i32) -> u16 {
    let get_status: extern "C" fn() -> i32 = unsafe { transmute(GET_CHARGE_STATUS as usize) };
    let status = get_status();
    let wired: u16 = if dc5v != 0 || status == 3 || status == 4 { 1 } else { 0 };
    // Bits 5..6: 1=Charging, 2=Discharging:Active, 3=Discharging:Inactive (full on charger)
    let charge_state: u16 = if status == 3 {
        1
    } else if status == 4 || wired != 0 {
        3
    } else {
        2
    };
    // Bits 7..8: 1=Good, 2=Low, 3=Critical
    let charge_level: u16 = if pct <= 10 {
        3
    } else if pct <= 20 {
        2
    } else {
        1
    };
    // Bit 0: Battery Present (1), Bits 1..2: Wired External Power, Bits 3..4: Wireless (0)
    1 | (wired << 1) | (charge_state << 5) | (charge_level << 7)
}

extern "C" fn wp2_bas_sync_c() {
    let _ = read_clamped_cap();
}

/// Replaces `read_blvl` (0x1017207D) in BAS_ATTRS[2].
/// Preserves r0-r3 and the 5th stack argument (`offset`) before tail-calling stock `read_blvl`.
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wp2_bas_read() {
    core::arch::naked_asm!(
        "push {{r0-r3, r4, lr}}",
        "bl {sync}",
        "pop {{r0-r3, r4, lr}}",
        "ldr r12, ={orig}",
        "bx r12",
        sync = sym wp2_bas_sync_c,
        orig = const STOCK_BAS_READ,
    )
}

/// GATT read handler for 0x2BED (Battery Level Status): returns 3 bytes [Flags=0, PowerState LE].
extern "C" fn wp2_bas_status_read(
    conn: usize,
    attr: usize,
    buf: *mut u8,
    len: u16,
    offset: u16,
) -> isize {
    let (_, pct, _) = read_clamped_cap();
    let get_dc5v: extern "C" fn() -> i32 = unsafe { transmute(GET_DC5V_STATUS as usize) };
    let ps = compute_power_state(pct, get_dc5v());
    let payload: [u8; 3] = [0x00, ps as u8, (ps >> 8) as u8];
    let gatt_read: extern "C" fn(usize, usize, *mut u8, u16, u16, *const u8, u16) -> isize =
        unsafe { transmute(BT_GATT_ATTR_READ as usize) };
    gatt_read(conn, attr, buf, len, offset, payload.as_ptr(), payload.len() as u16)
}

/// Replaces `bl 0x101CE70E` (get_dc5v_status) at 0x1014A4FE in power_manager's periodic check,
/// which runs both while charging and discharging.
/// Keeps BLE BAS 0x2A19 & 0x2BED and HFP AT+BIEV=2,%u in sync via GATT notify / HFP report.
pub extern "C" fn wp2_bat_report() -> i32 {
    let get_dc5v: extern "C" fn() -> i32 = unsafe { transmute(GET_DC5V_STATUS as usize) };
    let dc5v = get_dc5v();
    let (_, pct, prev) = read_clamped_cap();
    let ps = compute_power_state(pct, dc5v);
    unsafe {
        let notify: extern "C" fn(usize, usize, *const u8, u16) -> i32 =
            transmute(BT_GATT_NOTIFY as usize);
        if pct != prev {
            let _ = notify(
                0,
                &BAS_ATTRS[1] as *const BtGattAttr as usize,
                BAS_BATTERY_LEVEL_ADDR as *const u8,
                1,
            );
        }
        let ram = stub_ram();
        if ps != ram.last_bas_ps {
            ram.last_bas_ps = ps;
            let payload: [u8; 3] = [0x00, ps as u8, (ps >> 8) as u8];
            let _ = notify(
                0,
                &BAS_ATTRS[4] as *const BtGattAttr as usize,
                payload.as_ptr(),
                payload.len() as u16,
            );
        }
        let hfp_flags0 = core::ptr::read_volatile(HFP_CTX_ADDR as *const u8);
        let hfp_flags1 = core::ptr::read_volatile((HFP_CTX_ADDR + 1) as *const u8);
        // bit 0 of flags0 = HFP connected; bit 5 (0x20) of flags1 = HF battery indicator enabled
        if (hfp_flags0 & 1) != 0 && (hfp_flags1 & 0x20) != 0 {
            // Store (pct + 1) so 0 means "not yet reported since boot/disconnect"
            if ram.last_hfp_bat != pct.wrapping_add(1) {
                ram.last_hfp_bat = pct.wrapping_add(1);
                let report: extern "C" fn(u32) = transmute(HFP_BATTERY_REPORT as usize);
                report(pct as u32);
            }
        } else {
            ram.last_hfp_bat = 0;
        }
    }
    dc5v
}
