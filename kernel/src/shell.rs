// ============================================================================
// AMoonOS - Shell
// ============================================================================
// A simple command-line shell that reads from the keyboard buffer,
// displays typed characters on screen, and parses commands on Enter.
//
// Built-in commands:
//   help     - Show available commands
//   clear    - Clear the screen
//   about    - Show AMoonOS info
//   echo     - Print text
//   moon     - Show moon ASCII art :)
//   reboot   - Reboot the system
// ============================================================================

use crate::vga::{Vga, Color, ColorCode};
use crate::keyboard;

const MAX_CMD_LEN: usize = 78; // Max command length (screen width - prompt)

/// Main shell loop — runs forever, processing keyboard input
pub fn run(screen: &mut Vga) -> ! {
    let mut cmd_buf: [u8; MAX_CMD_LEN] = [0; MAX_CMD_LEN];
    let mut cmd_len: usize = 0;

    print_prompt(screen);

    loop {
        keyboard::poll();
        crate::drivers::poll_usb_keyboard();

        if let Some(key) = keyboard::read_key() {
            match key {
                // Enter — execute command
                b'\n' => {
                    screen.write_string("\n");
                    if cmd_len > 0 {
                        execute_command(screen, &cmd_buf, cmd_len);
                    }
                    cmd_len = 0;
                    print_prompt(screen);
                }

                // Backspace
                0x08 => {
                    if cmd_len > 0 {
                        cmd_len -= 1;
                        // Move cursor back, overwrite with space, move back again
                        screen.write_byte(0x08);
                        screen.write_byte(b' ');
                        screen.write_byte(0x08);
                    }
                }

                // Tab — autocomplete (simple: just insert spaces for now)
                b'\t' => {
                    let spaces = 4 - (cmd_len % 4);
                    for _ in 0..spaces {
                        if cmd_len < MAX_CMD_LEN {
                            cmd_buf[cmd_len] = b' ';
                            cmd_len += 1;
                            screen.write_byte(b' ');
                        }
                    }
                }

                // Escape — clear current line
                0x1B => {
                    // Erase what was typed
                    for _ in 0..cmd_len {
                        screen.write_byte(0x08);
                        screen.write_byte(b' ');
                        screen.write_byte(0x08);
                    }
                    cmd_len = 0;
                }

                // Regular printable character
                ch if ch >= 0x20 && ch <= 0x7E => {
                    if cmd_len < MAX_CMD_LEN {
                        cmd_buf[cmd_len] = ch;
                        cmd_len += 1;
                        screen.set_color(ColorCode::new(Color::White, Color::Black));
                        screen.write_byte(ch);
                    }
                }

                _ => {} // Ignore non-printable
            }
        } else {
            crate::atask::tick();
        }
    }
}

/// Print the shell prompt
fn print_prompt(screen: &mut Vga) {
    screen.set_color(ColorCode::new(Color::LightCyan, Color::Black));
    screen.write_string("amoonos");
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("> ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
}

/// Parse and execute a command
fn execute_command(screen: &mut Vga, buf: &[u8], len: usize) {
    // Extract command and args
    let input = &buf[..len];

    // Find first space to split command and args
    let mut cmd_end = len;
    for i in 0..len {
        if input[i] == b' ' {
            cmd_end = i;
            break;
        }
    }

    let cmd = &input[..cmd_end];

    // Skip spaces after command to get args
    let mut args_start = cmd_end;
    while args_start < len && input[args_start] == b' ' {
        args_start += 1;
    }
    let args = if args_start < len { Some(&input[args_start..len]) } else { None };

    // Match commands
    if bytes_eq(cmd, b"help") {
        cmd_help(screen);
    } else if bytes_eq(cmd, b"clear") || bytes_eq(cmd, b"cls") {
        cmd_clear(screen);
    } else if bytes_eq(cmd, b"about") {
        cmd_about(screen);
    } else if bytes_eq(cmd, b"echo") {
        cmd_echo(screen, args);
    } else if bytes_eq(cmd, b"moon") {
        cmd_moon(screen);
    } else if bytes_eq(cmd, b"reboot") {
        cmd_reboot();
    } else if bytes_eq(cmd, b"status") {
        cmd_status(screen);
    } else if bytes_eq(cmd, b"usbports") || bytes_eq(cmd, b"usb") || bytes_eq(cmd, b"xhci") {
        cmd_usbports(screen, false);
    } else if bytes_eq(cmd, b"usbscan") || bytes_eq(cmd, b"scan") {
        cmd_usbports(screen, true);
    } else if bytes_eq(cmd, b"rst") {
        cmd_usb_reset(screen, args);
    } else if bytes_eq(cmd, b"kbd") {
        cmd_usb_keyboard(screen, args);
    } else if bytes_eq(cmd, b"color") {
        cmd_color(screen, args);
    } else if bytes_eq(cmd, b"ls") || bytes_eq(cmd, b"dir") {
        cmd_ls(screen);
    } else if bytes_eq(cmd, b"cat") || bytes_eq(cmd, b"type") {
        cmd_cat(screen, args);
    } else if bytes_eq(cmd, b"write") {
        cmd_write(screen, args);
    } else if bytes_eq(cmd, b"touch") {
        cmd_touch(screen, args);
    } else if bytes_eq(cmd, b"rm") || bytes_eq(cmd, b"del") {
        cmd_rm(screen, args);
    } else if bytes_eq(cmd, b"adrv") || bytes_eq(cmd, b"drv") {
        cmd_adrv(screen, args);
    } else if bytes_eq(cmd, b"atask") || bytes_eq(cmd, b"top") {
        crate::atask::run(screen);
    } else if bytes_eq(cmd, b"run") {
        cmd_run_amc(screen, args);
    } else if bytes_eq(cmd, b"edit") {
        cmd_edit_amc(screen);
    } else if bytes_eq(cmd, b"demo") {
        cmd_demo_amc(screen);
    } else if bytes_eq(cmd, b"gfx") {
        crate::agfx::run_interactive();
        // After returning from graphics mode, screen state is restored
        screen.clear();
        screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
        screen.write_string("  Returned from AGfx graphics mode.\n");
    } else {
        // Unknown command
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  Unknown command: ");
        screen.set_color(ColorCode::new(Color::White, Color::Black));
        write_bytes(screen, cmd);
        screen.write_string("\n");
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string("  Type 'help' for available commands.\n");
    }
}

// ============================================================================
// Built-in Commands
// ============================================================================

fn cmd_help(screen: &mut Vga) {
    screen.set_color(ColorCode::new(Color::Yellow, Color::Black));
    screen.write_string("  AMoonOS Shell Commands:\n");
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  ---------------------------------\n");

    let commands: &[(&str, &str)] = &[
        ("help",          "Show this help message"),
        ("clear / cls",   "Clear the screen"),
        ("about",         "About AMoonOS"),
        ("echo <text>",   "Print text to screen"),
        ("moon",          "Show the moon"),
        ("status",        "Show system status"),
        ("usb / xhci",    "Show raw xHCI ports"),
        ("scan",          "Rescan xHCI ports"),
        ("rst <port>",    "Reset one xHCI port"),
        ("kbd",           "Init USB keyboard"),
        ("color <0-15>",  "Change text color"),
        ("ls / dir",      "List ramfs files"),
        ("cat <file>",    "Print a ramfs file"),
        ("write <f> <t>", "Write text to ramfs"),
        ("touch <file>",  "Create empty file"),
        ("rm <file>",     "Remove a ramfs file"),
        ("adrv",           "Load/list .adrv drivers"),
        ("atask / top",    "System monitor (btop-style)"),
        ("edit",           "AMoon code editor (.amc)"),
        ("run",            "Compile & run AMoon code"),
        ("demo",           "Run demo AMoon program"),
        ("gfx",            "Graphics mode (320x200)"),
        ("reboot",        "Reboot the system"),
    ];

    for (cmd, desc) in commands {
        screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
        screen.write_string("  ");
        screen.write_string(cmd);
        // Padding
        let pad = 16usize.saturating_sub(cmd.len());
        for _ in 0..pad {
            screen.write_byte(b' ');
        }
        screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
        screen.write_string(desc);
        screen.write_string("\n");
    }
}

fn cmd_clear(screen: &mut Vga) {
    screen.clear();
}

fn cmd_about(screen: &mut Vga) {
    screen.set_color(ColorCode::new(Color::Cyan, Color::Black));
    screen.write_string("\n");
    screen.write_string("   ___   __  __                   ___  ___\n");
    screen.write_string("  / _ | /  |/  |___  ___  ___    / _ \\/ __/\n");
    screen.write_string(" / __ |/ /|_/ / _ \\/ _ \\/ _ \\  / /_/ /\\ \\ \n");
    screen.write_string("/_/ |_/_/  /_/\\___/\\___/_//_/  \\____/___/ \n");
    screen.write_string("\n");

    screen.set_color(ColorCode::new(Color::White, Color::Black));
    screen.write_string("  AMoonOS v0.1.0\n");
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("  A bare-metal OS written in Assembly + Rust\n");
    screen.write_string("  Bootloader: x86 Real Mode -> Protected Mode (32-bit)\n");
    screen.write_string("  Kernel: Rust (no_std, no_main)\n");
    screen.write_string("  Author: CongMC\n");
    screen.set_color(ColorCode::new(Color::Yellow, Color::Black));
    screen.write_string("  The moon rises.\n\n");
}

fn cmd_echo(screen: &mut Vga, args: Option<&[u8]>) {
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    screen.write_string("  ");
    if let Some(text) = args {
        write_bytes(screen, text);
    }
    screen.write_string("\n");
}

fn cmd_moon(screen: &mut Vga) {
    screen.set_color(ColorCode::new(Color::Yellow, Color::Black));
    screen.write_string("\n");
    screen.write_string("        _..._      \n");
    screen.write_string("      .:::::::.    \n");
    screen.write_string("     :::::::::::   \n");
    screen.write_string("     :::::::::::   \n");
    screen.write_string("     `:::::::::'   \n");
    screen.write_string("       `':::''     \n");
    screen.write_string("         `'`       \n");
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("     The moon is   \n");
    screen.write_string("     always there  \n\n");
}

fn cmd_status(screen: &mut Vga) {
    screen.set_color(ColorCode::new(Color::Yellow, Color::Black));
    screen.write_string("  System Status:\n");
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  ---------------------------------\n");

    let items: &[(&str, &str, bool)] = &[
        ("VGA Driver",     "Active",         true),
        ("Long Mode",      "64-bit",         true),
        ("IDT",            "Loaded (256)",   true),
        ("PIC",            "Remapped",       true),
        ("Keyboard",       "PS/2/i8042",     crate::keyboard::is_available()),
        ("USB Keyboard",   "xHCI HID",       crate::drivers::usb_keyboard_debug().ready),
        ("Driver Core",    "Built-in .rs",   true),
        ("ADRV Loader",    "registry ready", true),
        ("Shell",          "Running",        true),
        ("Memory Mgr",     "PMM Active",     true),
        ("Filesystem",     "ramfs",          crate::fs::is_initialized()),
        ("Dynamic .adrv",   "loadable",       true),
    ];

    for (label, value, ok) in items {
        screen.write_string("  ");
        if *ok {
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

    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  ---------------------------------\n");
    let (px_w, px_h) = screen.pixel_size();
    let (cols, rows) = screen.text_size();
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("  Display: ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    screen.write_string(if screen.is_gop() { "GOP " } else { "VGA " });
    write_number(screen, px_w as u32);
    screen.write_string("x");
    write_number(screen, px_h as u32);
    screen.write_string(" text ");
    write_number(screen, cols as u32);
    screen.write_string("x");
    write_number(screen, rows as u32);
    screen.write_string("\n");

    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("  Memory:  ");
    screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
    write_number(screen, crate::pmm::free_mb() as u32);
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" MB free / ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, crate::pmm::total_mb() as u32);
    screen.write_string(" MB total\n");

    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("  FS:      ramfs, ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, crate::fs::file_count() as u32);
    screen.write_string(" files\n");

    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("  ADRV:    ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, crate::adrv::loaded_count() as u32);
    screen.write_string(" loaded\n");

    let driver_status = crate::drivers::status();
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("  PCI:     ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, driver_status.pci_devices as u32);
    screen.write_string(" functions\n");

    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("  USB:     ");
    if let Some(xhci) = driver_status.xhci {
        screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
        screen.write_string("xHCI ");
        screen.set_color(ColorCode::new(Color::White, Color::Black));
        screen.write_string("bus ");
        write_number(screen, xhci.bus as u32);
        screen.write_string(" dev ");
        write_number(screen, xhci.device as u32);
        screen.write_string(" fn ");
        write_number(screen, xhci.function as u32);
        screen.write_string(" mmio=");
        write_hex64(screen, xhci.mmio_base);
        screen.write_string("\n");

        if let Some(info) = driver_status.xhci_info {
            screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
            screen.write_string("  xHCI:    ");
            screen.set_color(ColorCode::new(Color::White, Color::Black));
            screen.write_string("ver ");
            write_hex16(screen, info.hci_version);
            screen.write_string(" ports ");
            write_number(screen, info.max_ports as u32);
            screen.write_string(" run ");
            screen.write_string(if info.basic_started { "yes" } else { "no" });
            screen.write_string(" own ");
            screen.write_string(if info.ownership_handoff { "yes" } else { "no" });
            screen.write_string(" conn ");
            write_number(screen, info.connected_ports as u32);
            screen.write_string(" en ");
            write_number(screen, info.enabled_ports as u32);
            screen.write_string(" rst ");
            write_number(screen, info.reset_ports as u32);
            screen.write_string("\n");
        }
    } else {
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string("No xHCI detected\n");
    }
}

fn cmd_usbports(screen: &mut Vga, refresh: bool) {
    let driver_status = if refresh {
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string("  Rescanning xHCI ports...\n");
        crate::drivers::refresh_xhci()
    } else {
        crate::drivers::status()
    };
    let Some(info) = driver_status.xhci_info else {
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  No xHCI info. Run status after driver init.\n");
        return;
    };

    screen.set_color(ColorCode::new(Color::Yellow, Color::Black));
    screen.write_string("  xHCI Port Status:\n");
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  ---------------------------------\n");

    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("  ports ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, info.max_ports as u32);
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" own ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    screen.write_string(if info.ownership_handoff { "yes" } else { "no" });
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" power ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, info.powered_ports as u32);
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" conn ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, info.connected_ports as u32);
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" en ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, info.enabled_ports as u32);
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" rst ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, info.reset_ports as u32);
    screen.write_string("\n");

    let limit = (info.max_ports as usize).min(crate::drivers::xhci::MAX_DEBUG_PORTS);
    for port in 0..limit {
        let raw = info.portsc_raw[port];
        let ccs = raw & 0x1 != 0;
        let ped = raw & 0x2 != 0;
        let pp = raw & (1 << 9) != 0;
        let speed = (raw >> 10) & 0xF;
        let change = (raw >> 17) & 0x7F;

        screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
        screen.write_string("  p");
        write_number(screen, (port + 1) as u32);
        screen.write_string(": ");
        screen.set_color(ColorCode::new(Color::White, Color::Black));
        write_hex32(screen, raw);
        screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
        screen.write_string(" ccs=");
        screen.write_byte(if ccs { b'1' } else { b'0' });
        screen.write_string(" ped=");
        screen.write_byte(if ped { b'1' } else { b'0' });
        screen.write_string(" pp=");
        screen.write_byte(if pp { b'1' } else { b'0' });
        screen.write_string(" spd=");
        write_number(screen, speed);
        screen.write_string(" chg=");
        write_hex32(screen, change);
        screen.write_string("\n");
    }

    if info.max_ports as usize > crate::drivers::xhci::MAX_DEBUG_PORTS {
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string("  Only first 32 ports shown.\n");
    }
}

fn cmd_usb_reset(screen: &mut Vga, args: Option<&[u8]>) {
    let Some(args) = args else {
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  Usage: rst <port>\n");
        return;
    };

    let Some(port) = parse_u8(args) else {
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  Usage: rst <port>\n");
        return;
    };

    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  Resetting xHCI port ");
    write_number(screen, port as u32);
    screen.write_string("...\n");

    let status = crate::drivers::reset_xhci_port(port);
    if status.xhci_info.is_none() {
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  Port reset failed.\n");
        return;
    }

    print_usb_status(screen, status.xhci_info.unwrap());
}

fn cmd_usb_keyboard(screen: &mut Vga, args: Option<&[u8]>) {
    let port = args.and_then(parse_u8).unwrap_or(0);
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  Initializing USB keyboard");
    if port != 0 {
        screen.write_string(" on port ");
        write_number(screen, port as u32);
    }
    screen.write_string("...\n");

    let ok = if port == 0 {
        crate::drivers::init_usb_keyboard()
    } else {
        crate::drivers::init_usb_keyboard_on_port(port)
    };

    if ok {
        screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
        screen.write_string("  USB keyboard ready.\n");
    } else {
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  USB keyboard not found.\n");
    }
    let dbg = crate::drivers::usb_keyboard_debug();
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  kbd stage=");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    screen.write_string(crate::drivers::usb_keyboard_stage_name(dbg.stage));
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string(" cc=");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, dbg.completion as u32);
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string(" port=");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, dbg.port as u32);
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string(" slot=");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, dbg.slot as u32);
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string(" ready=");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    screen.write_string(if dbg.ready { "yes" } else { "no" });
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string(" cls=");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, dbg.class as u32);
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("/");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, dbg.subclass as u32);
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("/");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, dbg.protocol as u32);
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string(" if=");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, dbg.iface_class as u32);
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("/");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, dbg.iface_subclass as u32);
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("/");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, dbg.iface_protocol as u32);
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string(" ep=");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_hex32(screen, dbg.endpoint_addr as u32);
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("/");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_hex32(screen, dbg.endpoint_attrs as u32);
    screen.write_string("\n");
}

fn print_usb_status(screen: &mut Vga, info: crate::drivers::xhci::XhciInfo) {
    screen.set_color(ColorCode::new(Color::Yellow, Color::Black));
    screen.write_string("  xHCI Port Status:\n");
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  ---------------------------------\n");

    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("  ports ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, info.max_ports as u32);
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" own ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    screen.write_string(if info.ownership_handoff { "yes" } else { "no" });
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" power ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, info.powered_ports as u32);
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" conn ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, info.connected_ports as u32);
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" en ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, info.enabled_ports as u32);
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" rst ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_number(screen, info.reset_ports as u32);
    screen.write_string("\n");

    let limit = (info.max_ports as usize).min(crate::drivers::xhci::MAX_DEBUG_PORTS);
    for port in 0..limit {
        let raw = info.portsc_raw[port];
        print_usb_port_line(screen, port, raw);
    }
}

fn print_usb_port_line(screen: &mut Vga, port: usize, raw: u32) {
    let ccs = raw & 0x1 != 0;
    let ped = raw & 0x2 != 0;
    let pp = raw & (1 << 9) != 0;
    let speed = (raw >> 10) & 0xF;
    let change = (raw >> 17) & 0x7F;

    screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
    screen.write_string("  p");
    write_number(screen, (port + 1) as u32);
    screen.write_string(": ");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
    write_hex32(screen, raw);
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string(" ccs=");
    screen.write_byte(if ccs { b'1' } else { b'0' });
    screen.write_string(" ped=");
    screen.write_byte(if ped { b'1' } else { b'0' });
    screen.write_string(" pp=");
    screen.write_byte(if pp { b'1' } else { b'0' });
    screen.write_string(" spd=");
    write_number(screen, speed);
    screen.write_string(" chg=");
    write_hex32(screen, change);
    screen.write_string("\n");
}

fn cmd_color(screen: &mut Vga, args: Option<&[u8]>) {
    if let Some(num) = args {
        let mut value: u8 = 0;
        let mut valid = false;
        for &ch in num {
            if ch >= b'0' && ch <= b'9' {
                value = value * 10 + (ch - b'0');
                valid = true;
            }
        }
        if valid && value <= 15 {
            let color = match value {
                0  => Color::Black,
                1  => Color::Blue,
                2  => Color::Green,
                3  => Color::Cyan,
                4  => Color::Red,
                5  => Color::Magenta,
                6  => Color::Brown,
                7  => Color::LightGray,
                8  => Color::DarkGray,
                9  => Color::LightBlue,
                10 => Color::LightGreen,
                11 => Color::LightCyan,
                12 => Color::LightRed,
                13 => Color::Pink,
                14 => Color::Yellow,
                _  => Color::White,
            };
            screen.set_color(ColorCode::new(color, Color::Black));
            screen.write_string("  Color changed!\n");
            return;
        }
    }
    screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
    screen.write_string("  Usage: color <0-15>\n");
}

fn cmd_ls(screen: &mut Vga) {
    screen.set_color(ColorCode::new(Color::Yellow, Color::Black));
    screen.write_string("  ramfs:\n");

    let mut count = 0u32;
    crate::fs::for_each(|info| {
        count += 1;
        screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
        screen.write_string("  ");
        write_bytes(screen, &info.name[..info.name_len]);
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string("  ");
        write_number(screen, info.len as u32);
        screen.write_string(" bytes\n");
    });

    if count == 0 {
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string("  <empty>\n");
    }
}

fn cmd_cat(screen: &mut Vga, args: Option<&[u8]>) {
    let Some(name) = args else {
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  Usage: cat <file>\n");
        return;
    };

    match crate::fs::read(name) {
        Ok(data) => {
            screen.set_color(ColorCode::new(Color::White, Color::Black));
            for &byte in data {
                match byte {
                    b'\n' => screen.write_string("\n"),
                    0x20..=0x7E | b'\t' => screen.write_byte(byte),
                    _ => screen.write_byte(b'.'),
                }
            }
            if data.last().copied() != Some(b'\n') {
                screen.write_string("\n");
            }
        }
        Err(err) => print_fs_error(screen, err),
    }
}

fn cmd_write(screen: &mut Vga, args: Option<&[u8]>) {
    let Some(args) = args else {
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  Usage: write <file> <text>\n");
        return;
    };

    let Some((name, data)) = split_once_space(args) else {
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  Usage: write <file> <text>\n");
        return;
    };

    match crate::fs::write(name, data) {
        Ok(()) => {
            screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
            screen.write_string("  Wrote ");
            write_number(screen, data.len() as u32);
            screen.write_string(" bytes.\n");
        }
        Err(err) => print_fs_error(screen, err),
    }
}

fn cmd_touch(screen: &mut Vga, args: Option<&[u8]>) {
    let Some(name) = args else {
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  Usage: touch <file>\n");
        return;
    };

    match crate::fs::touch(name) {
        Ok(()) => {
            screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
            screen.write_string("  Created file.\n");
        }
        Err(err) => print_fs_error(screen, err),
    }
}

fn cmd_rm(screen: &mut Vga, args: Option<&[u8]>) {
    let Some(name) = args else {
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  Usage: rm <file>\n");
        return;
    };

    match crate::fs::remove(name) {
        Ok(()) => {
            screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
            screen.write_string("  Removed file.\n");
        }
        Err(err) => print_fs_error(screen, err),
    }
}

fn cmd_adrv(screen: &mut Vga, args: Option<&[u8]>) {
    let Some(args) = args else {
        print_adrv_help(screen);
        return;
    };

    let (subcmd, rest) = split_command_args(args);
    if bytes_eq(subcmd, b"list") || bytes_eq(subcmd, b"ls") {
        cmd_adrv_list(screen);
    } else if bytes_eq(subcmd, b"load") {
        let Some(name) = rest else {
            screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
            screen.write_string("  Usage: adrv load <file.adrv>\n");
            return;
        };
        cmd_adrv_load(screen, name);
    } else if bytes_eq(subcmd, b"unload") || bytes_eq(subcmd, b"rm") {
        let Some(name) = rest else {
            screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
            screen.write_string("  Usage: adrv unload <file.adrv>\n");
            return;
        };
        cmd_adrv_unload(screen, name);
    } else if bytes_eq(subcmd, b"start") {
        let Some(name) = rest else {
            screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
            screen.write_string("  Usage: adrv start <file.adrv>\n");
            return;
        };
        cmd_adrv_start(screen, name);
    } else if bytes_eq(subcmd, b"stop") {
        let Some(name) = rest else {
            screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
            screen.write_string("  Usage: adrv stop <file.adrv>\n");
            return;
        };
        cmd_adrv_stop(screen, name);
    } else if bytes_eq(subcmd, b"info") {
        let Some(name) = rest else {
            screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
            screen.write_string("  Usage: adrv info <file.adrv>\n");
            return;
        };
        cmd_adrv_info(screen, name);
    } else {
        print_adrv_help(screen);
    }
}

fn print_adrv_help(screen: &mut Vga) {
    screen.set_color(ColorCode::new(Color::Yellow, Color::Black));
    screen.write_string("  ADRV dynamic driver loader\n");
    screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
    screen.write_string("  adrv list\n");
    screen.write_string("  adrv info <file.adrv>\n");
    screen.write_string("  adrv load <file.adrv>\n");
    screen.write_string("  adrv start <file.adrv>\n");
    screen.write_string("  adrv stop <file.adrv>\n");
    screen.write_string("  adrv unload <file.adrv>\n");
}

fn cmd_adrv_list(screen: &mut Vga) {
    screen.set_color(ColorCode::new(Color::Yellow, Color::Black));
    screen.write_string("  loaded .adrv drivers:\n");

    let mut count = 0u32;
    crate::adrv::for_each(|info| {
        count += 1;
        screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
        screen.write_string("  ");
        write_bytes(screen, &info.name[..info.name_len]);
        screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
        screen.write_string(" type=");
        screen.set_color(ColorCode::new(Color::White, Color::Black));
        screen.write_string(crate::adrv::type_name(info.driver_type));
        screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
        screen.write_string(" entry=");
        screen.set_color(ColorCode::new(Color::White, Color::Black));
        write_bytes(screen, &info.entry_name[..info.entry_name_len]);
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string(" payload=");
        write_number(screen, info.payload_len);
        screen.write_string(" state=");
        screen.set_color(ColorCode::new(Color::White, Color::Black));
        screen.write_string(crate::adrv::state_name(info.state));
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string(" status=");
        write_hex32(screen, info.last_status);
        screen.write_string("\n");
    });

    if count == 0 {
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string("  <none>\n");
    }
}

fn cmd_adrv_info(screen: &mut Vga, name: &[u8]) {
    match crate::fs::read(name) {
        Ok(data) => match crate::adrv::parse(data) {
            Ok(image) => {
                screen.set_color(ColorCode::new(Color::Yellow, Color::Black));
                screen.write_string("  .adrv image:\n");
                screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
                screen.write_string("  version ");
                screen.set_color(ColorCode::new(Color::White, Color::Black));
                write_number(screen, image.header.version as u32);
                screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
                screen.write_string(" type ");
                screen.set_color(ColorCode::new(Color::White, Color::Black));
                screen.write_string(crate::adrv::type_name(image.header.driver_type));
                screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
                screen.write_string(" entry ");
                screen.set_color(ColorCode::new(Color::White, Color::Black));
                write_bytes(screen, image.entry_name);
                screen.write_string("\n");

                screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
                screen.write_string("  payload ");
                screen.set_color(ColorCode::new(Color::White, Color::Black));
                write_number(screen, image.payload.len() as u32);
                screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
                screen.write_string(" bytes flags=");
                screen.set_color(ColorCode::new(Color::White, Color::Black));
                write_hex32(screen, image.header.flags);
                screen.write_string("\n");
            }
            Err(err) => print_adrv_error(screen, err),
        },
        Err(err) => print_fs_error(screen, err),
    }
}

fn cmd_adrv_load(screen: &mut Vga, name: &[u8]) {
    match crate::fs::read(name) {
        Ok(data) => match crate::adrv::load_named(name, data) {
            Ok(info) => {
                screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
                screen.write_string("  Loaded ");
                write_bytes(screen, &info.name[..info.name_len]);
                screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
                screen.write_string(" type=");
                screen.set_color(ColorCode::new(Color::White, Color::Black));
                screen.write_string(crate::adrv::type_name(info.driver_type));
                screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
                screen.write_string(" entry=");
                screen.set_color(ColorCode::new(Color::White, Color::Black));
                write_bytes(screen, &info.entry_name[..info.entry_name_len]);
                screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
                screen.write_string(" state=");
                screen.set_color(ColorCode::new(Color::White, Color::Black));
                screen.write_string(crate::adrv::state_name(info.state));
                screen.write_string("\n");
            }
            Err(err) => print_adrv_error(screen, err),
        },
        Err(err) => print_fs_error(screen, err),
    }
}

fn cmd_adrv_start(screen: &mut Vga, name: &[u8]) {
    match crate::adrv::start(name) {
        Ok(info) => {
            screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
            screen.write_string("  Started ");
            write_bytes(screen, &info.name[..info.name_len]);
            screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
            screen.write_string(" ABI=");
            screen.set_color(ColorCode::new(Color::White, Color::Black));
            write_number(screen, info.abi_version as u32);
            screen.set_color(ColorCode::new(Color::LightGray, Color::Black));
            screen.write_string(" status=");
            screen.set_color(ColorCode::new(Color::White, Color::Black));
            write_hex32(screen, info.last_status);
            screen.write_string("\n");
        }
        Err(err) => print_adrv_error(screen, err),
    }
}

fn cmd_adrv_stop(screen: &mut Vga, name: &[u8]) {
    match crate::adrv::stop(name) {
        Ok(info) => {
            screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
            screen.write_string("  Stopped ");
            write_bytes(screen, &info.name[..info.name_len]);
            screen.write_string("\n");
        }
        Err(err) => print_adrv_error(screen, err),
    }
}

fn cmd_adrv_unload(screen: &mut Vga, name: &[u8]) {
    match crate::adrv::unload(name) {
        Ok(()) => {
            screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
            screen.write_string("  Unloaded ");
            write_bytes(screen, name);
            screen.write_string("\n");
        }
        Err(err) => print_adrv_error(screen, err),
    }
}

fn cmd_reboot() {
    // Triple fault reboot: load invalid IDT and trigger interrupt
    unsafe {
        let null_idt: [u8; 6] = [0; 6];
        core::arch::asm!(
            "lidt [{}]",
            "int3",
            in(reg) null_idt.as_ptr(),
            options(noreturn)
        );
    }
}

// ============================================================================
// Helpers (no std, so we roll our own)
// ============================================================================

/// Compare two byte slices for equality
fn bytes_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for i in 0..a.len() {
        if a[i] != b[i] {
            return false;
        }
    }
    true
}

/// Write a byte slice to VGA screen
fn write_bytes(screen: &mut Vga, data: &[u8]) {
    for &byte in data {
        if byte >= 0x20 && byte <= 0x7E {
            screen.write_byte(byte);
        }
    }
}

fn split_once_space(input: &[u8]) -> Option<(&[u8], &[u8])> {
    for i in 0..input.len() {
        if input[i] == b' ' {
            let mut data_start = i + 1;
            while data_start < input.len() && input[data_start] == b' ' {
                data_start += 1;
            }
            if i > 0 && data_start < input.len() {
                return Some((&input[..i], &input[data_start..]));
            }
            return None;
        }
    }
    None
}

fn split_command_args(input: &[u8]) -> (&[u8], Option<&[u8]>) {
    let mut start = 0usize;
    while start < input.len() && input[start] == b' ' {
        start += 1;
    }
    let mut end = start;
    while end < input.len() && input[end] != b' ' {
        end += 1;
    }
    let mut rest_start = end;
    while rest_start < input.len() && input[rest_start] == b' ' {
        rest_start += 1;
    }
    let rest = if rest_start < input.len() {
        Some(&input[rest_start..])
    } else {
        None
    };
    (&input[start..end], rest)
}

fn parse_u8(input: &[u8]) -> Option<u8> {
    let mut value: u16 = 0;
    let mut valid = false;

    for &ch in input {
        if ch == b' ' {
            if valid {
                break;
            }
            continue;
        }
        if ch < b'0' || ch > b'9' {
            return None;
        }
        value = value * 10 + (ch - b'0') as u16;
        if value > u8::MAX as u16 {
            return None;
        }
        valid = true;
    }

    if valid { Some(value as u8) } else { None }
}

fn print_fs_error(screen: &mut Vga, err: crate::fs::FsError) {
    screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
    screen.write_string("  FS error: ");
    match err {
        crate::fs::FsError::InvalidName => screen.write_string("invalid name"),
        crate::fs::FsError::NameTooLong => screen.write_string("name too long"),
        crate::fs::FsError::FileTooLarge => screen.write_string("file too large"),
        crate::fs::FsError::NotFound => screen.write_string("not found"),
        crate::fs::FsError::NoSpace => screen.write_string("no space"),
    }
    screen.write_string("\n");
}

fn print_adrv_error(screen: &mut Vga, err: crate::adrv::LoadError) {
    screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
    screen.write_string("  ADRV error: ");
    screen.write_string(crate::adrv::error_name(err));
    screen.write_string("\n");
}

// ============================================================================
// ACom (.amc) Commands
// ============================================================================

/// Source code buffer for the editor (shared across edit/run)
static mut AMC_SOURCE: [u8; 2048] = [0; 2048];
static mut AMC_SOURCE_LEN: usize = 0;

/// Run AMoon code — either from editor buffer or inline
fn cmd_run_amc(screen: &mut Vga, args: Option<&[u8]>) {
    let (source, source_len) = if let Some(code) = args {
        // Inline: `run print "hello"`
        (code.as_ptr(), code.len())
    } else {
        // Run from editor buffer
        unsafe {
            if AMC_SOURCE_LEN == 0 {
                screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
                screen.write_string("  No program loaded. Use 'edit' or 'run <code>'\n");
                return;
            }
            (core::ptr::addr_of!(AMC_SOURCE) as *const u8, AMC_SOURCE_LEN)
        }
    };

    let source_slice = unsafe { core::slice::from_raw_parts(source, source_len) };

    // Compile
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  [ACom] Compiling...\n");

    let mut compiler = crate::acom::Compiler::new();
    let mut bytecode = crate::acom::Bytecode::new();
    compiler.compile(source_slice, &mut bytecode);

    if !bytecode.valid {
        screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
        screen.write_string("  [ACom] Compilation failed!\n");
        return;
    }

    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  [ACom] ");
    write_number(screen, bytecode.code_len as u32);
    screen.write_string(" bytes code, ");
    write_number(screen, bytecode.strings_len as u32);
    screen.write_string(" bytes strings\n");
    screen.write_string("  [AMvm] Running...\n");
    screen.set_color(ColorCode::new(Color::White, Color::Black));

    // Execute
    let mut vm = crate::amvm::Vm::new();
    vm.execute(&bytecode, screen);

    screen.write_string("\n");
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  [AMvm] Program finished.\n");
    screen.set_color(ColorCode::new(Color::White, Color::Black));
}

/// Simple line editor for AMoon code
fn cmd_edit_amc(screen: &mut Vga) {
    screen.set_color(ColorCode::new(Color::Cyan, Color::Black));
    screen.write_string("  +----- AMoon Editor -----+\n");
    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  | Type AMoon code line by line.\n");
    screen.write_string("  | Enter empty line to finish.\n");
    screen.write_string("  | Type :clear to reset.\n");
    screen.write_string("  | Type :run to compile & run.\n");
    screen.set_color(ColorCode::new(Color::Cyan, Color::Black));
    screen.write_string("  +---------------------------+\n");

    unsafe { AMC_SOURCE_LEN = 0; }

    let mut line_num: u32 = 1;

    loop {
        // Print line number
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string("  ");
        if line_num < 10 { screen.write_byte(b' '); }
        write_number(screen, line_num);
        screen.set_color(ColorCode::new(Color::Cyan, Color::Black));
        screen.write_string("| ");
        screen.set_color(ColorCode::new(Color::Yellow, Color::Black));

        // Read a line of input
        let mut line_buf: [u8; 72] = [0; 72];
        let mut line_len: usize = 0;

        loop {
            if let Some(key) = crate::keyboard::read_key() {
                match key {
                    b'\n' => {
                        screen.write_string("\n");
                        break;
                    }
                    0x08 => {
                        if line_len > 0 {
                            line_len -= 1;
                            screen.write_byte(0x08);
                            screen.write_byte(b' ');
                            screen.write_byte(0x08);
                        }
                    }
                    ch if ch >= 0x20 && ch <= 0x7E => {
                        if line_len < 72 {
                            line_buf[line_len] = ch;
                            line_len += 1;
                            screen.write_byte(ch);
                        }
                    }
                    0x1B => {
                        // ESC - cancel
                        screen.write_string("\n");
                        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
                        screen.write_string("  [Editor] Cancelled.\n");
                        return;
                    }
                    _ => {}
                }
            }
        }

        // Check for editor commands
        if line_len == 0 {
            // Empty line = finish editing
            screen.set_color(ColorCode::new(Color::LightGreen, Color::Black));
            screen.write_string("  [Editor] ");
            unsafe { write_number(screen, AMC_SOURCE_LEN as u32); }
            screen.write_string(" bytes saved. Use 'run' to execute.\n");
            return;
        }

        if line_len >= 4 && line_buf[0] == b':' {
            let editor_cmd = &line_buf[1..line_len];
            if bytes_eq_prefix(editor_cmd, b"clear") {
                unsafe { AMC_SOURCE_LEN = 0; }
                line_num = 1;
                screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
                screen.write_string("  [Editor] Buffer cleared.\n");
                continue;
            } else if bytes_eq_prefix(editor_cmd, b"run") {
                screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
                screen.write_string("  [Editor] Compiling & running...\n");
                cmd_run_amc(screen, None);
                return;
            } else if bytes_eq_prefix(editor_cmd, b"list") {
                // Show current source
                screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
                unsafe {
                    for i in 0..AMC_SOURCE_LEN {
                        screen.write_byte(AMC_SOURCE[i]);
                    }
                }
                continue;
            }
        }

        // Append line to source buffer
        unsafe {
            if AMC_SOURCE_LEN + line_len + 1 < 2048 {
                AMC_SOURCE[AMC_SOURCE_LEN..AMC_SOURCE_LEN + line_len]
                    .copy_from_slice(&line_buf[..line_len]);
                AMC_SOURCE_LEN += line_len;
                AMC_SOURCE[AMC_SOURCE_LEN] = b'\n';
                AMC_SOURCE_LEN += 1;
            } else {
                screen.set_color(ColorCode::new(Color::LightRed, Color::Black));
                screen.write_string("  [Editor] Buffer full!\n");
            }
        }

        line_num += 1;
    }
}

/// Run a demo AMoon program to showcase ACom
fn cmd_demo_amc(screen: &mut Vga) {
    let demo = b"# AMoonOS Demo Program\n# Written in AMoon Language\n\ncolor 14\nprintln \"=== Welcome to AMoon Language! ===\"\ncolor 15\nnewline\n\ncolor 11\nprintln \"Counting from 1 to 5:\"\ncolor 10\nlet counter = 0\nloop 5\nadd counter 1\nprint \"  > \"\nprintvar counter\nnewline\nend\n\nnewline\ncolor 14\nprintln \"Math demo:\"\ncolor 15\nlet x = 100\nlet y = 42\nprint \"  x = \"\nprintvar x\nnewline\nprint \"  y = \"\nprintvar y\nnewline\nadd x 50\nprint \"  x + 50 = \"\nprintvar x\nnewline\nsub y 12\nprint \"  y - 12 = \"\nprintvar y\nnewline\n\nnewline\ncolor 3\nif x == 150\nprintln \"  x equals 150!\"\nend\n\nnewline\ncolor 13\nprintln \"AMoon Language - Powered by ACom\"\ncolor 8\nprintln \"The moon rises.\"\n\nexit\n";

    screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
    screen.write_string("  [ACom] Loading demo program...\n");

    let mut compiler = crate::acom::Compiler::new();
    let mut bytecode = crate::acom::Bytecode::new();
    compiler.compile(demo, &mut bytecode);

    if bytecode.valid {
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string("  [ACom] Compiled: ");
        write_number(screen, bytecode.code_len as u32);
        screen.write_string(" bytes code\n");
        screen.write_string("  [AMvm] Running...\n\n");

        let mut vm = crate::amvm::Vm::new();
        vm.execute(&bytecode, screen);

        screen.write_string("\n");
        screen.set_color(ColorCode::new(Color::DarkGray, Color::Black));
        screen.write_string("  [AMvm] Demo finished.\n");
    } else {
        screen.set_color(ColorCode::new(Color::Red, Color::Black));
        screen.write_string("  [ACom] Demo compilation failed!\n");
    }
    screen.set_color(ColorCode::new(Color::White, Color::Black));
}

/// Write a u32 number to screen
fn write_number(screen: &mut Vga, mut num: u32) {
    if num == 0 {
        screen.write_byte(b'0');
        return;
    }
    let mut buf: [u8; 10] = [0; 10];
    let mut len = 0;
    while num > 0 && len < 10 {
        buf[len] = b'0' + (num % 10) as u8;
        num /= 10;
        len += 1;
    }
    for i in (0..len).rev() {
        screen.write_byte(buf[i]);
    }
}

fn write_hex64(screen: &mut Vga, value: u64) {
    screen.write_string("0x");
    let mut started = false;
    for shift in [60u32, 56, 52, 48, 44, 40, 36, 32, 28, 24, 20, 16, 12, 8, 4, 0] {
        let nibble = ((value >> shift) & 0xF) as u8;
        if nibble != 0 || started || shift == 0 {
            started = true;
            screen.write_byte(if nibble < 10 { b'0' + nibble } else { b'a' + nibble - 10 });
        }
    }
}

fn write_hex16(screen: &mut Vga, value: u16) {
    screen.write_string("0x");
    for shift in [12u32, 8, 4, 0] {
        let nibble = ((value >> shift) & 0xF) as u8;
        screen.write_byte(if nibble < 10 { b'0' + nibble } else { b'a' + nibble - 10 });
    }
}

fn write_hex32(screen: &mut Vga, value: u32) {
    screen.write_string("0x");
    for shift in [28u32, 24, 20, 16, 12, 8, 4, 0] {
        let nibble = ((value >> shift) & 0xF) as u8;
        screen.write_byte(if nibble < 10 { b'0' + nibble } else { b'a' + nibble - 10 });
    }
}

/// Compare byte slice with prefix
fn bytes_eq_prefix(a: &[u8], b: &[u8]) -> bool {
    if a.len() < b.len() { return false; }
    for i in 0..b.len() {
        if a[i] != b[i] { return false; }
    }
    true
}
