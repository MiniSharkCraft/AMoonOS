// ============================================================================
// AMoonOS - PS/2 Keyboard Driver
// ============================================================================
// Handles IRQ1 keyboard interrupts, translates Scan Code Set 1 to ASCII,
// and stores keypresses in a circular buffer for the shell to consume.
// ============================================================================

use crate::port::{inb, outb, io_wait};

const PS2_DATA: u16 = 0x60;
const PS2_STATUS: u16 = 0x64;
const PS2_COMMAND: u16 = 0x64;

const STATUS_OUTPUT_FULL: u8 = 1 << 0;
const STATUS_INPUT_FULL: u8 = 1 << 1;

const CMD_READ_CONFIG: u8 = 0x20;
const CMD_WRITE_CONFIG: u8 = 0x60;
const CMD_DISABLE_PORT1: u8 = 0xAD;
const CMD_DISABLE_PORT2: u8 = 0xA7;
const CMD_ENABLE_PORT1: u8 = 0xAE;
const CMD_TEST_PORT1: u8 = 0xAB;

const KBD_ENABLE_SCANNING: u8 = 0xF4;
const KBD_ACK: u8 = 0xFA;

// Circular input buffer (no heap needed!)
const BUF_SIZE: usize = 128;
static mut KEY_BUFFER: [u8; BUF_SIZE] = [0; BUF_SIZE];
static mut BUF_HEAD: usize = 0;
static mut BUF_TAIL: usize = 0;

// Modifier key state
static mut SHIFT_HELD: bool = false;
static mut CAPS_LOCK: bool = false;
static mut PS2_AVAILABLE: bool = false;
static mut KEY_DOWN: [bool; 128] = [false; 128];

fn wait_input_clear() -> bool {
    for _ in 0..100_000 {
        if unsafe { inb(PS2_STATUS) } & STATUS_INPUT_FULL == 0 {
            return true;
        }
        unsafe { io_wait(); }
    }
    false
}

fn wait_output_full() -> bool {
    for _ in 0..100_000 {
        if unsafe { inb(PS2_STATUS) } & STATUS_OUTPUT_FULL != 0 {
            return true;
        }
        unsafe { io_wait(); }
    }
    false
}

fn read_data_timeout() -> Option<u8> {
    if wait_output_full() {
        Some(unsafe { inb(PS2_DATA) })
    } else {
        None
    }
}

fn write_command(cmd: u8) -> bool {
    if !wait_input_clear() {
        return false;
    }
    unsafe { outb(PS2_COMMAND, cmd); }
    true
}

fn write_data(data: u8) -> bool {
    if !wait_input_clear() {
        return false;
    }
    unsafe { outb(PS2_DATA, data); }
    true
}

fn flush_output() {
    for _ in 0..32 {
        if unsafe { inb(PS2_STATUS) } & STATUS_OUTPUT_FULL == 0 {
            break;
        }
        let _ = unsafe { inb(PS2_DATA) };
        unsafe { io_wait(); }
    }
}

/// Probe and initialize the legacy i8042/PS/2 keyboard path.
pub fn init() -> bool {
    unsafe { PS2_AVAILABLE = false; }

    let status = unsafe { inb(PS2_STATUS) };
    if status == 0xFF {
        return false;
    }

    let _ = write_command(CMD_DISABLE_PORT1);
    let _ = write_command(CMD_DISABLE_PORT2);
    flush_output();

    if !write_command(CMD_READ_CONFIG) {
        return false;
    }
    let mut config = match read_data_timeout() {
        Some(value) => value,
        None => return false,
    };

    // Disable IRQs while programming, keep Set 2 -> Set 1 translation enabled.
    config &= !(1 << 0);
    config &= !(1 << 1);
    config |= 1 << 6;
    if !write_command(CMD_WRITE_CONFIG) || !write_data(config) {
        return false;
    }

    let port1_ok = if write_command(CMD_TEST_PORT1) {
        read_data_timeout() == Some(0x00)
    } else {
        false
    };

    if !write_command(CMD_ENABLE_PORT1) {
        return false;
    }

    if !write_command(CMD_READ_CONFIG) {
        return false;
    }
    config = match read_data_timeout() {
        Some(value) => value,
        None => return false,
    };
    config |= 1 << 0; // IRQ1
    config |= 1 << 6; // translation to Scan Code Set 1
    config &= !(1 << 1);
    if !write_command(CMD_WRITE_CONFIG) || !write_data(config) {
        return false;
    }

    flush_output();
    let scanning_ok = write_data(KBD_ENABLE_SCANNING) && read_data_timeout() == Some(KBD_ACK);
    let available = port1_ok || scanning_ok;
    unsafe { PS2_AVAILABLE = available; }
    available
}

pub fn is_available() -> bool {
    unsafe { PS2_AVAILABLE }
}

/// Poll the legacy PS/2 controller once.
///
/// Real UEFI hardware may not route IRQ1 through the legacy PIC after
/// ExitBootServices, but the 8042 data port can still work for built-in
/// laptop keyboards. This keeps the shell usable even when interrupts do not
/// deliver keyboard scancodes.
pub fn poll() {
    if !is_available() {
        return;
    }

    unsafe {
        let status = inb(PS2_STATUS);

        if status & 0x01 != 0 {
            let scancode = inb(PS2_DATA);
            handle_scancode(scancode);
        }
    }
}

/// Called from ISR — translate scancode and push to buffer
pub fn handle_scancode(scancode: u8) {
    unsafe {
        // Key release (bit 7 set)
        if scancode & 0x80 != 0 {
            let released = scancode & 0x7F;
            if (released as usize) < BUF_SIZE {
                KEY_DOWN[released as usize] = false;
            }
            match released {
                0x2A | 0x36 => SHIFT_HELD = false, // Left/Right Shift released
                _ => {}
            }
            return;
        }

        if (scancode as usize) < BUF_SIZE {
            if KEY_DOWN[scancode as usize] {
                return;
            }
            KEY_DOWN[scancode as usize] = true;
        }

        // Key press
        match scancode {
            0x2A | 0x36 => { SHIFT_HELD = true; return; }   // Shift pressed
            0x3A => { CAPS_LOCK = !CAPS_LOCK; return; }     // Caps Lock toggle
            _ => {}
        }

        // Translate scancode to ASCII
        if let Some(ch) = scancode_to_ascii(scancode, SHIFT_HELD, CAPS_LOCK) {
            push_key(ch);
        }
    }
}

/// Push a key into the circular buffer
unsafe fn push_key(ch: u8) {
    let next = (BUF_HEAD + 1) % BUF_SIZE;
    if next != BUF_TAIL {
        // Buffer not full
        KEY_BUFFER[BUF_HEAD] = ch;
        BUF_HEAD = next;
    }
    // If full, drop the keypress (simple overflow handling)
}

pub fn push_ascii(ch: u8) {
    unsafe { push_key(ch); }
}

/// Pop a key from the buffer (returns None if empty)
pub fn read_key() -> Option<u8> {
    unsafe {
        if BUF_TAIL == BUF_HEAD {
            None
        } else {
            let ch = KEY_BUFFER[BUF_TAIL];
            BUF_TAIL = (BUF_TAIL + 1) % BUF_SIZE;
            Some(ch)
        }
    }
}

/// Check if there are keys waiting
#[allow(dead_code)]
pub fn has_key() -> bool {
    unsafe { BUF_TAIL != BUF_HEAD }
}

/// Scan Code Set 1 → ASCII translation table
fn scancode_to_ascii(scancode: u8, shift: bool, caps: bool) -> Option<u8> {
    // Normal (unshifted) characters for scan codes 0x00-0x39
    let normal: &[u8] = b"\0\x1B1234567890-=\x08\tqwertyuiop[]\n\0asdfghjkl;'`\0\\zxcvbnm,./\0*\0 ";
    //                     0  1  2345678901234  5  6789...

    // Shifted characters
    let shifted: &[u8] = b"\0\x1B!@#$%^&*()_+\x08\tQWERTYUIOP{}\n\0ASDFGHJKL:\"~\0|ZXCVBNM<>?\0*\0 ";

    if (scancode as usize) >= normal.len() {
        // Handle special keys
        return match scancode {
            0x47 => Some(b'7'), // Numpad 7 (Home)
            0x48 => None,       // Arrow Up (TODO)
            0x49 => Some(b'9'), // Numpad 9 (PgUp)
            0x4B => None,       // Arrow Left (TODO)
            0x4D => None,       // Arrow Right (TODO)
            0x4F => Some(b'1'), // Numpad 1 (End)
            0x50 => None,       // Arrow Down (TODO)
            0x51 => Some(b'3'), // Numpad 3 (PgDn)
            0x52 => Some(b'0'), // Numpad 0 (Ins)
            0x53 => Some(b'.'), // Numpad . (Del)
            _ => None,
        };
    }

    let ch = if shift {
        shifted[scancode as usize]
    } else {
        normal[scancode as usize]
    };

    // Apply Caps Lock (only affects letters)
    let ch = if caps && ch.is_ascii_alphabetic() {
        if shift {
            ch.to_ascii_lowercase()
        } else {
            ch.to_ascii_uppercase()
        }
    } else {
        ch
    };

    if ch == 0 {
        None
    } else {
        Some(ch)
    }
}
