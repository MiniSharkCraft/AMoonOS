// ============================================================================
// AMoonOS - Physical Memory Manager (PMM)
// ============================================================================
// Bitmap allocator: 1 bit per 4KB page. 0 = free, 1 = used.
// Reads the BIOS E820 memory map stored by the bootloader at 0x0500.
// Supports up to 256MB RAM (65536 pages = 8KB bitmap).
//
// Layout:
//   0x04FC       - u16: number of E820 entries
//   0x0500+      - E820 entries (24 bytes each)
// ============================================================================

const PAGE_SIZE: usize = 4096;
const MAX_PAGES: usize = 65536;        // 256MB
const BITMAP_SIZE: usize = MAX_PAGES / 32; // 2048 x u32

static mut BITMAP: [u32; BITMAP_SIZE] = [0xFFFFFFFF; BITMAP_SIZE]; // all used
static mut FREE_PAGES: usize = 0;
static mut TOTAL_PAGES: usize = 0;

/// E820 memory map entry (24 bytes, as stored by BIOS INT 15h/E820)
#[repr(C, packed)]
struct E820Entry {
    base:       u64,
    length:     u64,
    entry_type: u32,
    acpi_attrs: u32,
}

/// Initialize PMM from E820 map left by bootloader
pub fn init() {
    let count = unsafe { *(0x04FC as *const u16) } as usize;

    for i in 0..count {
        let addr = 0x0500 + i * 24;
        let entry = unsafe { &*(addr as *const E820Entry) };
        let base   = entry.base;
        let length = entry.length;
        let etype  = entry.entry_type;

        if etype == 1 && length > 0 {
            // Round base up and end down to page boundaries
            let start = ((base + PAGE_SIZE as u64 - 1) / PAGE_SIZE as u64) as usize;
            let end   = ((base + length) / PAGE_SIZE as u64) as usize;

            for page in start..end.min(MAX_PAGES) {
                mark_free(page);
                unsafe { FREE_PAGES += 1; TOTAL_PAGES += 1; }
            }
        }
    }

    // Reserve first 1MB (BIOS, VGA, bootloader, kernel, stack)
    for page in 0..(0x100000 / PAGE_SIZE).min(MAX_PAGES) {
        if !is_used(page) {
            mark_used(page);
            unsafe { if FREE_PAGES > 0 { FREE_PAGES -= 1; } }
        }
    }
}

/// Allocate one physical page, returns physical address or None
pub fn alloc_page() -> Option<usize> {
    unsafe {
        for i in 0..BITMAP_SIZE {
            if BITMAP[i] != 0xFFFFFFFF {
                for bit in 0..32u32 {
                    if BITMAP[i] & (1 << bit) == 0 {
                        BITMAP[i] |= 1 << bit;
                        FREE_PAGES = FREE_PAGES.saturating_sub(1);
                        return Some((i * 32 + bit as usize) * PAGE_SIZE);
                    }
                }
            }
        }
        None
    }
}

/// Free a previously allocated physical page
pub fn free_page(addr: usize) {
    let page = addr / PAGE_SIZE;
    if page < MAX_PAGES && is_used(page) {
        mark_free(page);
        unsafe { FREE_PAGES += 1; }
    }
}

/// Allocate `count` contiguous pages, returns physical base address
pub fn alloc_pages(count: usize) -> Option<usize> {
    if count == 0 { return None; }
    unsafe {
        let mut run_start = 0;
        let mut run_len   = 0;

        for page in 0..MAX_PAGES {
            if !is_used(page) {
                if run_len == 0 { run_start = page; }
                run_len += 1;
                if run_len == count {
                    for p in run_start..run_start + count {
                        mark_used(p);
                        FREE_PAGES = FREE_PAGES.saturating_sub(1);
                    }
                    return Some(run_start * PAGE_SIZE);
                }
            } else {
                run_len = 0;
            }
        }
        None
    }
}

pub fn free_pages()  -> usize { unsafe { FREE_PAGES } }
pub fn total_pages() -> usize { unsafe { TOTAL_PAGES } }
pub fn free_mb()     -> usize { unsafe { FREE_PAGES * PAGE_SIZE / (1024 * 1024) } }
pub fn total_mb()    -> usize { unsafe { TOTAL_PAGES * PAGE_SIZE / (1024 * 1024) } }

fn mark_used(page: usize) {
    unsafe { BITMAP[page / 32] |= 1u32 << (page % 32); }
}

fn mark_free(page: usize) {
    unsafe { BITMAP[page / 32] &= !(1u32 << (page % 32)); }
}

fn is_used(page: usize) -> bool {
    if page >= MAX_PAGES { return true; }
    unsafe { BITMAP[page / 32] & (1u32 << (page % 32)) != 0 }
}
