// ============================================================================
// AMoonOS - Kernel Heap Allocator
// ============================================================================
// First-fit free-list allocator over a 4MB heap region.
// Uses PMM to grab contiguous pages, then manages a linked list of free blocks.
//
// Block layout (each allocation):
//   [BlockHeader | <user data> | padding]
//
// BlockHeader (16 bytes, aligned):
//   size:    usize  - total block size including header
//   free:    bool   - is this block free?
//   magic:   u32    - 0xDEADBEEF sanity check
//   _pad:    ...    - alignment padding
// ============================================================================

use core::alloc::{GlobalAlloc, Layout};
use core::ptr;
use crate::pmm;

const HEAP_PAGES: usize = 1024;          // 4MB heap (1024 * 4096)
const HEAP_SIZE:  usize = HEAP_PAGES * 4096;
const MAGIC:      u32   = 0xDEADBEEF;
const MIN_BLOCK:  usize = core::mem::size_of::<BlockHeader>() + 16;

/// Free-list block header (must be power-of-2 sized for alignment)
#[repr(C)]
struct BlockHeader {
    size:  usize,   // total size of this block (header + data)
    free:  u8,      // 1 = free, 0 = used
    magic: u32,     // sanity: 0xDEADBEEF
    _pad:  [u8; 3], // pad to 16 bytes
}


static mut HEAP_START: usize = 0;
static mut HEAP_INITIALIZED: bool = false;

pub struct KernelAllocator;

/// Initialize heap — called once from main before any alloc
pub fn init() {
    unsafe {
        if let Some(base) = pmm::alloc_pages(HEAP_PAGES) {
            HEAP_START = base;
            // Write initial free block covering entire heap
            let hdr = base as *mut BlockHeader;
            (*hdr).size  = HEAP_SIZE;
            (*hdr).free  = 1;
            (*hdr).magic = MAGIC;
            (*hdr)._pad  = [0u8; 3];
            HEAP_INITIALIZED = true;
        }
        // if alloc_pages returns None, heap stays uninitialized — alloc returns null
    }
}

pub fn is_initialized() -> bool {
    unsafe { HEAP_INITIALIZED }
}

unsafe fn header_at(addr: usize) -> *mut BlockHeader {
    addr as *mut BlockHeader
}

unsafe impl GlobalAlloc for KernelAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !HEAP_INITIALIZED { return ptr::null_mut(); }

        let align    = layout.align().max(16);
        let data_size = (layout.size() + align - 1) & !(align - 1);
        let needed   = core::mem::size_of::<BlockHeader>() + data_size;

        let mut cur = HEAP_START;
        let heap_end = HEAP_START + HEAP_SIZE;

        while cur + core::mem::size_of::<BlockHeader>() <= heap_end {
            let hdr = header_at(cur);

            // Sanity check
            if (*hdr).magic != MAGIC { return ptr::null_mut(); }

            if (*hdr).free == 1 && (*hdr).size >= needed {
                // Split block if leftover is large enough
                let leftover = (*hdr).size - needed;
                if leftover >= MIN_BLOCK {
                    let next_addr = cur + needed;
                    let next = header_at(next_addr);
                    (*next).size  = leftover;
                    (*next).free  = 1;
                    (*next).magic = MAGIC;
                    (*next)._pad  = [0u8; 3];
                    (*hdr).size   = needed;
                }

                (*hdr).free = 0;
                return (cur + core::mem::size_of::<BlockHeader>()) as *mut u8;
            }

            cur += (*hdr).size;
        }

        ptr::null_mut()
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        if !HEAP_INITIALIZED || ptr.is_null() { return; }

        let hdr_addr = (ptr as usize) - core::mem::size_of::<BlockHeader>();
        let hdr = header_at(hdr_addr);

        if (*hdr).magic != MAGIC { return; } // corrupted, ignore
        (*hdr).free = 1;

        // Coalesce forward
        let heap_end = HEAP_START + HEAP_SIZE;
        let cur = hdr_addr;
        loop {
            let h = header_at(cur);
            if (*h).magic != MAGIC { break; }
            let next = cur + (*h).size;
            if next + core::mem::size_of::<BlockHeader>() > heap_end { break; }
            let nh = header_at(next);
            if (*nh).magic != MAGIC || (*nh).free == 0 { break; }
            // merge h and nh
            (*h).size += (*nh).size;
            (*nh).magic = 0; // invalidate merged header
        }
    }
}

#[global_allocator]
static ALLOCATOR: KernelAllocator = KernelAllocator;
