// ============================================================================
// AMoonOS Kernel - Main Entry Point
// ============================================================================
// A bare-metal kernel written in Rust. No std, no allocator, just raw metal.
// ============================================================================

#![no_std]
#![no_main]
#![feature(alloc_error_handler)]

extern crate alloc;

mod vga;
mod port;
mod idt;
mod keyboard;
mod shell;
mod atask;
pub mod acom;
pub mod amvm;
pub mod agfx;
pub mod pmm;
pub mod heap;
pub mod drivers;
pub mod adrv;
pub mod fs;

use core::panic::PanicInfo;
use vga::{Color, Vga, ColorCode};

fn serial_putb(b: u8) {
    unsafe {
        // Real hardware may have COM1 disabled; serial debug must not block boot.
        for _ in 0..100_000u32 {
            let lsr: u8;
            core::arch::asm!("in al, dx", in("dx") 0x3FDu16, out("al") lsr, options(nostack, nomem));
            if lsr & 0x20 != 0 {
                core::arch::asm!("out dx, al", in("dx") 0x3F8u16, in("al") b, options(nostack, nomem));
                return;
            }
        }
    }
}

fn serial_write(s: &[u8]) {
    for &b in s { serial_putb(b); }
}

fn serial_hex64(val: u64) {
    for shift in [60u32, 56, 52, 48, 44, 40, 36, 32, 28, 24, 20, 16, 12, 8, 4, 0] {
        let nibble = ((val >> shift) & 0xF) as u8;
        serial_putb(if nibble < 10 { b'0' + nibble } else { b'a' + nibble - 10 });
    }
}

/// Kernel entry point - called from bootloader (boot.asm)
#[no_mangle]
#[link_section = ".text._start"]
pub extern "C" fn _start() -> ! {
    serial_write(b"[KERN] _start reached\r\n");

    // Debug: print GOP framebuffer base so we can detect if it's above 4GB
    let fb_base = unsafe { *(0x04E0 as *const u64) };
    serial_write(b"[KERN] fb_base=0x");
    serial_hex64(fb_base);
    serial_write(b"\r\n");

    let fb_width  = unsafe { *(0x04E8 as *const u32) };
    let fb_height = unsafe { *(0x04EC as *const u32) };
    serial_write(b"[KERN] fb_wh=");
    serial_hex64(fb_width as u64);
    serial_putb(b'x');
    serial_hex64(fb_height as u64);
    serial_write(b"\r\n");

    let mut screen = Vga::new();
    screen.clear();

    // Direct framebuffer test: draw a white bar at top so we can confirm
    // writes reach the display regardless of text rendering.
    if fb_base > 0x0010_0000 {
        let stride = unsafe { *(0x04F0 as *const u32) } as usize;
        let w = unsafe { *(0x04E8 as *const u32) } as usize;
        let fb = fb_base as *mut u32;
        let bar_h = 8usize;
        for y in 0..bar_h {
            for x in 0..w {
                unsafe { *fb.add(y * stride + x) = 0x00FF_FFFF; } // white
            }
        }
    }

    // ---- Boot splash ----
    screen.set_color(ColorCode::new(Color::Cyan, Color::Black));
    screen.write_string("\n");
    screen.write_string("   ___   __  __                   ___  ___\n");
    screen.write_string("  / _ | /  |/  |___  ___  ___    / _ \\/ __/\n");
    screen.write_string(" / __ |/ /|_/ / _ \\/ _ \\/ _ \\  / /_/ /\\ \\ \n");
    screen.write_string("/_/ |_/_/  /_/\\___/\\___/_//_/  \\____/___/ \n");
    screen.write_string("\n");

    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("  AMoonOS v0.1.0 - ");
    screen.set_color(ColorCode::new(Color::Yellow, Color::Black));
    screen.write_string("A Rust-powered Operating System\n");

    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  -----------------------------------------------\n\n");

    // ---- Initialize subsystems ----
    print_status(&mut screen, "VGA Driver", "Initialized", true);
    print_status(&mut screen, "Long Mode", "Active (64-bit)", true);

    // Initialize PMM
    pmm::init();
    print_status(&mut screen, "PMM", "Ready", true);

    // Initialize heap allocator (4MB from PMM)
    heap::init();
    print_status(&mut screen, "Heap", if heap::is_initialized() { "4MB ready" } else { "FAILED" }, heap::is_initialized());

    fs::init();
    print_status(&mut screen, "Filesystem", "ramfs ready", fs::is_initialized());

    let driver_status = drivers::init();
    serial_write(b"[KERN] pci_devices=0x");
    serial_hex64(driver_status.pci_devices as u64);
    serial_write(b"\r\n");
    if let Some(xhci) = driver_status.xhci {
        serial_write(b"[KERN] xhci=");
        serial_hex64(xhci.mmio_base);
        serial_write(b"\r\n");
        print_status(&mut screen, "PCI", "Scanned", true);
        print_status(
            &mut screen,
            "USB",
            if let Some(info) = driver_status.xhci_info {
                if info.basic_started { "xHCI running" } else { "xHCI MMIO ready" }
            } else {
                "xHCI PCI only"
            },
            xhci.mmio_base != 0,
        );
    } else {
        serial_write(b"[KERN] xhci=none\r\n");
        print_status(&mut screen, "PCI", "Scanned", true);
        print_status(&mut screen, "USB", "No xHCI", false);
    }

    let keyboard_ready = keyboard::init();
    serial_write(b"[KERN] ps2_keyboard=");
    if keyboard_ready {
        serial_write(b"ready\r\n");
    } else {
        serial_write(b"missing\r\n");
    }

    let usb_keyboard_ready = drivers::init_usb_keyboard();
    serial_write(b"[KERN] usb_keyboard=");
    if usb_keyboard_ready {
        serial_write(b"ready\r\n");
    } else {
        serial_write(b"missing\r\n");
    }

    // Initialize IDT + PIC
    idt::init();
    print_status(&mut screen, "IDT", "Loaded (256 entries)", true);
    print_status(&mut screen, "PIC", "Remapped (0x20/0x28)", true);
    print_status(
        &mut screen,
        "Keyboard",
        if keyboard_ready { "PS/2/i8042 ready" } else { "No PS/2/i8042" },
        keyboard_ready,
    );
    print_status(
        &mut screen,
        "USB Keyboard",
        if usb_keyboard_ready { "ready" } else { "manual kbd" },
        usb_keyboard_ready,
    );

    screen.write_string("\n");
    screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
    screen.write_string("  >> All systems go!\n");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    screen.write_string("  >> Welcome to AMoonOS. The moon rises.\n");
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  >> Type 'help' for available commands.\n\n");

    // ---- Launch Shell ----
    shell::run(&mut screen);
}

/// Print a formatted status line
fn print_status(screen: &mut Vga, label: &str, value: &str, ok: bool) {
    screen.write_string("  ");
    if ok {
        screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
        screen.write_string("[ OK ] ");
    } else {
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string("[ -- ] ");
    }
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(label);
    screen.write_string(": ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    screen.write_string(value);
    screen.write_string("\n");
}

/// Called by exception ISRs to display error and halt
pub fn panic_exception(msg: &str) -> ! {
    let mut screen = Vga::new();
    screen.set_color(ColorCode::new(Color::White, Color::Red));
    screen.write_string("\n !! CPU EXCEPTION: ");
    screen.write_string(msg);
    screen.write_string(" !! \n");
    screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
    screen.write_string("\n  System halted. Please reboot.\n");
    loop {
        unsafe { core::arch::asm!("cli", "hlt"); }
    }
}

/// OOM handler
#[alloc_error_handler]
fn alloc_error(_layout: core::alloc::Layout) -> ! {
    let mut screen = Vga::new();
    screen.set_color(ColorCode::new(Color::White, Color::Red));
    screen.write_string("\n !! OUT OF MEMORY !!\n");
    loop { unsafe { core::arch::asm!("cli", "hlt"); } }
}

/// Panic handler
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let mut screen = Vga::new();
    screen.set_color(ColorCode::new(Color::Red, Color::Black));
    screen.write_string("\n\n  !! KERNEL PANIC !!\n  ");

    if let Some(location) = info.location() {
        screen.write_string("at ");
        screen.write_string(location.file());
        screen.write_string("\n");
    }

    if let Some(msg) = info.message().as_str() {
        screen.write_string("  ");
        screen.write_string(msg);
        screen.write_string("\n");
    }

    loop {
        unsafe { core::arch::asm!("cli", "hlt"); }
    }
}
