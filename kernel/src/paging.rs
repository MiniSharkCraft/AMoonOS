// ============================================================================
// AMoonOS - Paging (32-bit PSE Identity Map)
// ============================================================================
// Uses 4MB "big pages" (PSE) — no page tables needed, just 1 Page Directory.
// Identity maps the full 4GB: virtual address == physical address.
//
// Page Directory Entry (4MB PSE):
//   bit 7 (PS)  = 1  → 4MB page
//   bit 2 (U/S) = 0  → supervisor only
//   bit 1 (R/W) = 1  → read/write
//   bit 0 (P)   = 1  → present
//
// Enabling sequence:
//   1. Set CR4.PSE (bit 4) to enable 4MB pages
//   2. Load CR3 with physical address of page directory
//   3. Set CR0.PG (bit 31) to enable paging
// ============================================================================

// 1024 entries, each covering 4MB = 4GB total
const PD_ENTRIES: usize = 1024;
const PAGE_4MB:   u32   = 4 * 1024 * 1024;

// PDE flags
const PDE_PRESENT:    u32 = 1 << 0;
const PDE_WRITABLE:   u32 = 1 << 1;
const PDE_BIG_PAGE:   u32 = 1 << 7; // PS bit — 4MB page

// Page directory: 1024 × u32, must be 4KB-aligned
// #[repr(align(4096))] ensures correct alignment
#[repr(C, align(4096))]
struct PageDirectory {
    entries: [u32; PD_ENTRIES],
}

static mut PAGE_DIR: PageDirectory = PageDirectory {
    entries: [0u32; PD_ENTRIES],
};

/// Initialize and enable paging (identity map, 4MB PSE pages)
pub fn init() {
    unsafe {
        // Fill page directory: entry i maps [i*4MB .. (i+1)*4MB)
        for i in 0..PD_ENTRIES {
            PAGE_DIR.entries[i] = (i as u32 * PAGE_4MB)
                | PDE_BIG_PAGE
                | PDE_WRITABLE
                | PDE_PRESENT;
        }

        let pd_addr = core::ptr::addr_of!(PAGE_DIR) as u32;

        core::arch::asm!(
            // 1. Enable PSE in CR4
            "mov eax, cr4",
            "or  eax, 0x10",    // bit 4 = PSE
            "mov cr4, eax",

            // 2. Load CR3 with page directory address
            "mov cr3, {pd}",

            // 3. Enable paging in CR0
            "mov eax, cr0",
            "or  eax, 0x80000000",  // bit 31 = PG
            "mov cr0, eax",

            pd = in(reg) pd_addr,
            out("eax") _,
            options(nostack),
        );
    }
}
