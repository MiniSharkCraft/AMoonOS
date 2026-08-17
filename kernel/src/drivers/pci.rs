// ============================================================================
// AMoonOS - PCI Bus Scanner
// ============================================================================
// Uses legacy PCI config I/O ports (0xCF8/0xCFC). This is enough to discover
// the xHCI USB controller on most BIOS/UEFI x86_64 machines.
// ============================================================================

use crate::port::{inl, outl};

const CONFIG_ADDRESS: u16 = 0xCF8;
const CONFIG_DATA: u16 = 0xCFC;
const INVALID_VENDOR: u16 = 0xFFFF;

const CLASS_SERIAL_BUS: u8 = 0x0C;
const SUBCLASS_USB: u8 = 0x03;
const PROGIF_XHCI: u8 = 0x30;

#[derive(Clone, Copy)]
pub struct XhciController {
    pub bus: u8,
    pub device: u8,
    pub function: u8,
    pub vendor_id: u16,
    pub device_id: u16,
    pub mmio_base: u64,
}

#[derive(Clone, Copy)]
pub struct ScanSummary {
    pub devices: u16,
    pub xhci: Option<XhciController>,
}

#[derive(Clone, Copy)]
struct PciFunction {
    bus: u8,
    device: u8,
    function: u8,
    vendor_id: u16,
    device_id: u16,
    class_code: u8,
    subclass: u8,
    prog_if: u8,
}

pub fn scan() -> ScanSummary {
    let mut devices = 0u16;
    let mut xhci = None;

    for bus in 0u16..=255 {
        for device in 0u8..32 {
            let vendor = read_vendor(bus as u8, device, 0);
            if vendor == INVALID_VENDOR {
                continue;
            }

            let header_type = read_u8(bus as u8, device, 0, 0x0E);
            let functions = if header_type & 0x80 != 0 { 8 } else { 1 };

            for function in 0u8..functions {
                let vendor = read_vendor(bus as u8, device, function);
                if vendor == INVALID_VENDOR {
                    continue;
                }

                devices = devices.saturating_add(1);
                let func = read_function(bus as u8, device, function, vendor);

                if xhci.is_none()
                    && func.class_code == CLASS_SERIAL_BUS
                    && func.subclass == SUBCLASS_USB
                    && func.prog_if == PROGIF_XHCI
                {
                    xhci = Some(XhciController {
                        bus: func.bus,
                        device: func.device,
                        function: func.function,
                        vendor_id: func.vendor_id,
                        device_id: func.device_id,
                        mmio_base: read_bar_mmio_base(func.bus, func.device, func.function, 0),
                    });
                }
            }
        }
    }

    ScanSummary { devices, xhci }
}

fn read_function(bus: u8, device: u8, function: u8, vendor_id: u16) -> PciFunction {
    let reg0 = read_u32(bus, device, function, 0x00);
    let reg2 = read_u32(bus, device, function, 0x08);

    PciFunction {
        bus,
        device,
        function,
        vendor_id,
        device_id: (reg0 >> 16) as u16,
        class_code: (reg2 >> 24) as u8,
        subclass: (reg2 >> 16) as u8,
        prog_if: (reg2 >> 8) as u8,
    }
}

fn read_bar_mmio_base(bus: u8, device: u8, function: u8, bar_index: u8) -> u64 {
    let offset = 0x10 + (bar_index * 4);
    let low = read_u32(bus, device, function, offset);

    if low & 0x1 != 0 {
        return 0;
    }

    let base_low = (low & 0xFFFF_FFF0) as u64;
    let bar_type = (low >> 1) & 0x3;

    if bar_type == 0x2 {
        let high = read_u32(bus, device, function, offset + 4) as u64;
        (high << 32) | base_low
    } else {
        base_low
    }
}

fn read_vendor(bus: u8, device: u8, function: u8) -> u16 {
    read_u32(bus, device, function, 0x00) as u16
}

fn read_u8(bus: u8, device: u8, function: u8, offset: u8) -> u8 {
    let value = read_u32(bus, device, function, offset & !0x3);
    ((value >> ((offset & 0x3) * 8)) & 0xFF) as u8
}

fn read_u32(bus: u8, device: u8, function: u8, offset: u8) -> u32 {
    let address = 0x8000_0000u32
        | ((bus as u32) << 16)
        | ((device as u32) << 11)
        | ((function as u32) << 8)
        | ((offset as u32) & 0xFC);

    unsafe {
        outl(CONFIG_ADDRESS, address);
        inl(CONFIG_DATA)
    }
}
