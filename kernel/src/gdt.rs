// ============================================================================
// AMoonOS - GDT (Global Descriptor Table)
// ============================================================================
// Reload GDT from kernel space so it doesn't get overwritten.
// ============================================================================

#[repr(C, packed)]
struct GdtEntry {
    limit_low: u16,
    base_low: u16,
    base_mid: u8,
    access: u8,
    flags_limit_hi: u8,
    base_hi: u8,
}

#[repr(C, packed)]
struct GdtDescriptor {
    limit: u16,
    base: u32,
}

#[repr(C, align(8))]
struct Gdt {
    entries: [GdtEntry; 3],
}

static GDT: Gdt = Gdt {
    entries: [
        // Null descriptor
        GdtEntry { limit_low: 0, base_low: 0, base_mid: 0, access: 0, flags_limit_hi: 0, base_hi: 0 },
        // Code segment: 0x00000000 - 0xFFFFFFFF, exec/read, ring 0
        GdtEntry { limit_low: 0xFFFF, base_low: 0, base_mid: 0, access: 0x9A, flags_limit_hi: 0xCF, base_hi: 0 },
        // Data segment: 0x00000000 - 0xFFFFFFFF, read/write, ring 0
        GdtEntry { limit_low: 0xFFFF, base_low: 0, base_mid: 0, access: 0x92, flags_limit_hi: 0xCF, base_hi: 0 },
    ],
};

pub fn init() {
    unsafe {
        let desc = GdtDescriptor {
            limit: (core::mem::size_of::<Gdt>() - 1) as u16,
            base: core::ptr::addr_of!(GDT) as u32,
        };
        core::arch::asm!(
            "lgdt [{}]",
            // Reload segment registers
            "mov ax, 0x10",
            "mov ds, ax",
            "mov es, ax",
            "mov fs, ax",
            "mov gs, ax",
            "mov ss, ax",
            // Far jump to reload CS
            "push 0x08",
            "lea eax, [2f]",
            "push eax",
            "retf",
            "2:",
            in(reg) &desc,
            out("eax") _,
            options(nostack)
        );
    }
}
