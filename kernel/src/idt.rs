// ============================================================================
// AMoonOS - IDT (Interrupt Descriptor Table) & PIC  [64-bit Long Mode]
// ============================================================================
// 64-bit IDT: 16 bytes per entry (vs 8 in 32-bit).
// PIC remapping identical to 32-bit version.
//
// Interrupt layout after PIC remap:
//   0x00-0x1F  = CPU exceptions
//   0x20-0x27  = PIC1 (IRQ 0-7: timer, keyboard, ...)
//   0x28-0x2F  = PIC2 (IRQ 8-15: RTC, mouse, ...)
// ============================================================================

use crate::port::{inb, outb, io_wait};

const PIC1_COMMAND: u16 = 0x20;
const PIC1_DATA:    u16 = 0x21;
const PIC2_COMMAND: u16 = 0xA0;
const PIC2_DATA:    u16 = 0xA1;

const PIC1_OFFSET: u8 = 0x20;
const PIC2_OFFSET: u8 = 0x28;

const ICW1_INIT: u8 = 0x11;
const ICW4_8086: u8 = 0x01;
const PIC_EOI:   u8 = 0x20;

/// 64-bit IDT entry — 16 bytes
#[repr(C, packed)]
#[derive(Clone, Copy)]
struct IdtEntry {
    offset_low:  u16,   // handler bits [15:0]
    selector:    u16,   // GDT code segment (0x08 = code64)
    ist:         u8,    // interrupt stack table index (0 = none)
    type_attr:   u8,    // P | DPL | type  (0x8E = present, ring0, 64-bit gate)
    offset_mid:  u16,   // handler bits [31:16]
    offset_high: u32,   // handler bits [63:32]
    reserved:    u32,   // must be 0
}

impl IdtEntry {
    const fn empty() -> Self {
        IdtEntry {
            offset_low: 0, selector: 0, ist: 0, type_attr: 0,
            offset_mid: 0, offset_high: 0, reserved: 0,
        }
    }

    fn set_handler(&mut self, handler: unsafe extern "C" fn(), cs: u16) {
        let addr = handler as u64;
        self.offset_low  = addr as u16;
        self.offset_mid  = (addr >> 16) as u16;
        self.offset_high = (addr >> 32) as u32;
        self.selector    = cs;      // code segment from current GDTR (read at runtime)
        self.ist         = 0;
        self.type_attr   = 0x8E;    // Present, Ring0, 64-bit Interrupt Gate
        self.reserved    = 0;
    }
}

/// IDTR format for 64-bit mode (10 bytes: 2-byte limit + 8-byte base)
#[repr(C, packed)]
struct IdtDescriptor {
    limit: u16,
    base:  u64,
}

const IDT_SIZE: usize = 256;
static mut IDT: [IdtEntry; IDT_SIZE] = [IdtEntry::empty(); IDT_SIZE];

/// Initialize IDT + PIC and enable interrupts
pub fn init() {
    unsafe {
        remap_pic();

        // Read the current code segment selector from the UEFI/bootloader GDT.
        // This is needed because UEFI may not use selector 0x08 for its 64-bit
        // code segment — OVMF typically uses 0x38. Using the wrong selector in
        // IDT entries causes #GP on interrupt dispatch.
        let cs: u16;
        core::arch::asm!("mov {0:x}, cs", out(reg) cs, options(nomem, nostack));

        // CPU exceptions
        IDT[0].set_handler(isr_divide_by_zero, cs);
        IDT[6].set_handler(isr_invalid_opcode, cs);
        IDT[8].set_handler(isr_double_fault, cs);
        IDT[13].set_handler(isr_general_protection, cs);
        IDT[14].set_handler(isr_page_fault, cs);

        // Hardware interrupts
        IDT[0x20].set_handler(isr_timer, cs);       // IRQ0: PIT
        IDT[0x21].set_handler(isr_keyboard, cs);    // IRQ1: Keyboard

        let idt_desc = IdtDescriptor {
            limit: (core::mem::size_of::<[IdtEntry; IDT_SIZE]>() - 1) as u16,
            base:  core::ptr::addr_of!(IDT) as u64,
        };

        core::arch::asm!(
            "lidt [{}]",
            in(reg) &idt_desc,
            options(nostack)
        );

        // Unmask IRQ1 (keyboard) only — timer fires too fast before shell ready
        // Unmask IRQ0 (timer) + IRQ1 (keyboard)
        outb(PIC1_DATA, 0xFC);
        outb(PIC2_DATA, 0xFF);

        core::arch::asm!("sti");
    }
}

unsafe fn remap_pic() {
    let mask1 = inb(PIC1_DATA);
    let mask2 = inb(PIC2_DATA);

    outb(PIC1_COMMAND, ICW1_INIT); io_wait();
    outb(PIC2_COMMAND, ICW1_INIT); io_wait();

    outb(PIC1_DATA, PIC1_OFFSET); io_wait();
    outb(PIC2_DATA, PIC2_OFFSET); io_wait();

    outb(PIC1_DATA, 4); io_wait();
    outb(PIC2_DATA, 2); io_wait();

    outb(PIC1_DATA, ICW4_8086); io_wait();
    outb(PIC2_DATA, ICW4_8086); io_wait();

    outb(PIC1_DATA, mask1);
    outb(PIC2_DATA, mask2);
}

pub unsafe fn send_eoi(irq: u8) {
    if irq >= 8 { outb(PIC2_COMMAND, PIC_EOI); }
    outb(PIC1_COMMAND, PIC_EOI);
}

// ============================================================================
// ISR Stubs — 64-bit Long Mode
// pusha/popa don't exist in 64-bit; save caller-saved regs individually.
// iretd → iretq
// ============================================================================

/// IRQ0: Timer — inline EOI to avoid stack-alignment issues with `call`
#[unsafe(naked)]
#[no_mangle]
unsafe extern "C" fn isr_timer() {
    core::arch::naked_asm!(
        "push rax",
        "mov al, 0x20",   // EOI command
        "out 0x20, al",   // PIC1_COMMAND = 0x20
        "pop rax",
        "iretq",
    );
}

/// IRQ1: Keyboard — use rbx (callee-saved) to align stack before call
#[unsafe(naked)]
#[no_mangle]
unsafe extern "C" fn isr_keyboard() {
    core::arch::naked_asm!(
        "push rax", "push rbx", "push rcx", "push rdx",
        "push rsi", "push rdi",
        "push r8",  "push r9",  "push r10", "push r11",
        "mov rbx, rsp",   // save RSP in rbx (callee-saved, preserved across call)
        "and rsp, -16",   // force 16-byte alignment
        "call {f}",
        "mov rsp, rbx",   // restore RSP
        "pop r11",  "pop r10",  "pop r9",   "pop r8",
        "pop rdi",  "pop rsi",
        "pop rdx",  "pop rcx",  "pop rbx",  "pop rax",
        "iretq",
        f = sym isr_keyboard_inner,
    );
}

unsafe extern "C" fn isr_keyboard_inner() {
    let scancode = inb(0x60);
    crate::keyboard::handle_scancode(scancode);
    send_eoi(1);
}

// ---- CPU Exception Handlers (halt-forever) ----

#[unsafe(naked)]
#[no_mangle]
unsafe extern "C" fn isr_divide_by_zero() {
    core::arch::naked_asm!("jmp {f}", f = sym isr_divide_by_zero_inner);
}
fn isr_divide_by_zero_inner() -> ! { crate::panic_exception("DIVIDE BY ZERO (#DE)"); }

#[unsafe(naked)]
#[no_mangle]
unsafe extern "C" fn isr_invalid_opcode() {
    core::arch::naked_asm!("jmp {f}", f = sym isr_invalid_opcode_inner);
}
fn isr_invalid_opcode_inner() -> ! { crate::panic_exception("INVALID OPCODE (#UD)"); }

#[unsafe(naked)]
#[no_mangle]
unsafe extern "C" fn isr_double_fault() {
    core::arch::naked_asm!("jmp {f}", f = sym isr_double_fault_inner);
}
fn isr_double_fault_inner() -> ! { crate::panic_exception("DOUBLE FAULT (#DF)"); }

#[unsafe(naked)]
#[no_mangle]
unsafe extern "C" fn isr_general_protection() {
    core::arch::naked_asm!("jmp {f}", f = sym isr_general_protection_inner);
}
fn isr_general_protection_inner() -> ! { crate::panic_exception("GENERAL PROTECTION FAULT (#GP)"); }

#[unsafe(naked)]
#[no_mangle]
unsafe extern "C" fn isr_page_fault() {
    core::arch::naked_asm!("jmp {f}", f = sym isr_page_fault_inner);
}
fn isr_page_fault_inner() -> ! { crate::panic_exception("PAGE FAULT (#PF)"); }
