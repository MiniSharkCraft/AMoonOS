// ============================================================================
// AMoonOS - Driver Subsystem
// ============================================================================
// Early drivers are built into the kernel as Rust modules. Future loadable
// drivers will use the .adrv container parsed by crate::adrv.
// ============================================================================

pub mod pci;
pub mod xhci;

#[derive(Clone, Copy)]
pub struct DriverStatus {
    pub pci_devices: u16,
    pub xhci: Option<pci::XhciController>,
    pub xhci_info: Option<xhci::XhciInfo>,
}

static mut STATUS: DriverStatus = DriverStatus {
    pci_devices: 0,
    xhci: None,
    xhci_info: None,
};

pub fn init() -> DriverStatus {
    let pci_summary = pci::scan();
    let xhci_info = match pci_summary.xhci {
        Some(controller) => xhci::inspect(controller),
        None => None,
    };
    let status = DriverStatus {
        pci_devices: pci_summary.devices,
        xhci: pci_summary.xhci,
        xhci_info,
    };

    unsafe {
        STATUS = status;
    }

    status
}

#[allow(dead_code)]
pub fn status() -> DriverStatus {
    unsafe { STATUS }
}

pub fn refresh_xhci() -> DriverStatus {
    unsafe {
        if let Some(controller) = STATUS.xhci {
            STATUS.xhci_info = xhci::inspect(controller);
        }
        STATUS
    }
}

pub fn reset_xhci_port(port_number: u8) -> DriverStatus {
    unsafe {
        if let Some(controller) = STATUS.xhci {
            STATUS.xhci_info = xhci::reset_port(controller, port_number);
        }
        STATUS
    }
}

pub fn init_usb_keyboard() -> bool {
    unsafe {
        match STATUS.xhci {
            Some(controller) => xhci::init_keyboard(controller),
            None => false,
        }
    }
}

pub fn init_usb_keyboard_on_port(port_number: u8) -> bool {
    unsafe {
        match STATUS.xhci {
            Some(controller) => xhci::init_keyboard_on_port(controller, port_number),
            None => false,
        }
    }
}

pub fn poll_usb_keyboard() {
    xhci::poll_keyboard();
}

pub fn usb_keyboard_debug() -> xhci::KeyboardDebug {
    xhci::keyboard_debug()
}

pub fn usb_keyboard_stage_name(stage: u8) -> &'static str {
    xhci::keyboard_stage_name(stage)
}
