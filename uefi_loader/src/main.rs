// ============================================================================
// AMoonOS UEFI Bootloader
// ============================================================================
// Runs as EFI/BOOT/BOOTX64.EFI on UEFI systems / Ventoy USB.
//
// What this does:
//   1. Open \kernel.elf from the EFI system partition
//   2. Parse ELF64 headers, load PT_LOAD segments to their physical addresses
//   3. Convert UEFI memory map → E820 at 0x04FC/0x0500 (for kernel PMM)
//   4. Build identity page tables at 0x70000 (same layout as trampoline)
//   5. Exit boot services
//   6. Switch CR3, set RSP = 0x90000, jump to kernel _start
//
// UEFI is already in 64-bit long mode, so we skip all real-mode / PM
// transition that boot.asm + trampoline.asm handle in the BIOS path.
// ============================================================================

#![no_std]
#![no_main]

use r_efi::efi;
use r_efi::efi::{Handle, PhysicalAddress, Status};

// Raw UEFI constants (MemoryType / AllocateType are plain u32 in r-efi 4.x)
const MEM_LOADER_DATA: u32    = 2;
const ALLOC_ADDRESS: u32      = 2;
use r_efi::protocols::{file, graphics_output, loaded_image, simple_file_system};

// ─── ELF64 ───────────────────────────────────────────────────────────────────

#[repr(C)]
struct Elf64Ehdr {
    e_ident:     [u8; 16],
    e_type:      u16,
    e_machine:   u16,
    e_version:   u32,
    e_entry:     u64,
    e_phoff:     u64,
    e_shoff:     u64,
    e_flags:     u32,
    e_ehsize:    u16,
    e_phentsize: u16,
    e_phnum:     u16,
    e_shentsize: u16,
    e_shnum:     u16,
    e_shstrndx:  u16,
}

#[repr(C)]
struct Elf64Phdr {
    p_type:   u32,
    p_flags:  u32,
    p_offset: u64,
    p_vaddr:  u64,
    p_paddr:  u64,
    p_filesz: u64,
    p_memsz:  u64,
    p_align:  u64,
}

const PT_LOAD: u32 = 1;
const ELF_MAGIC: u32 = 0x464C457F; // 0x7F 'E' 'L' 'F'

// ─── E820 (written for kernel PMM at 0x04FC/0x0500) ──────────────────────────

const BOOT_ADRV_BASE_ADDR: *mut u64 = 0x04D0 as *mut u64;
const BOOT_ADRV_LEN_ADDR:  *mut u32 = 0x04D8 as *mut u32;
const BOOT_ADRV_BASE: u64 = 0x80000;
const BOOT_ADRV_MAX: usize = 4096;

#[repr(C, packed)]
struct E820Entry {
    base:       u64,
    length:     u64,
    entry_type: u32,
    acpi_attrs: u32,
}

const E820_COUNT_ADDR: *mut u16 = 0x04FC as *mut u16;
const E820_BASE:  usize = 0x0500;
const E820_LIMIT: u16   = 128;

// ─── Kernel page-table layout (matches trampoline.asm) ───────────────────────

const PML4: u64 = 0x70000; // 1 page
const PDPT: u64 = 0x71000; // 1 page
const PD0:  u64 = 0x72000; // covers 0–1 GB
const PD1:  u64 = 0x73000; // covers 1–2 GB
const PD2:  u64 = 0x74000; // covers 2–3 GB
const PD3:  u64 = 0x75000; // covers 3–4 GB
const TRAMPOLINE: u64 = 0x77000; // low code stub used after ExitBootServices
const KERN_STACK: u64 = 0x90000;
const KERN_STACK_BASE: u64 = 0x88000;
const KERN_STACK_PAGES: usize = ((KERN_STACK - KERN_STACK_BASE) / 4096) as usize;

// ─── EFI_FILE_INFO GUID: {09576E92-6D3F-11D2-8E39-00A0C969723B} ─────────────
// Laid out in memory exactly as the UEFI spec (LE for the first 3 words).
#[repr(C, align(4))]
struct RawGuid([u8; 16]);

const FILE_INFO_GUID: RawGuid = RawGuid([
    0x92, 0x6E, 0x57, 0x09, // data1 = 0x09576E92 in LE
    0x3F, 0x6D,              // data2 = 0x6D3F in LE
    0xD2, 0x11,              // data3 = 0x11D2 in LE
    0x8E, 0x39,              // clock_seq
    0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B, // node
]);

// EFI_FILE_INFO layout (sizes are fixed regardless of filename)
#[repr(C)]
struct EfiFileInfo {
    _size:             u64,
    file_size:         u64,
    _physical_size:    u64,
    _create:           [u8; 16],
    _access:           [u8; 16],
    _modify:           [u8; 16],
    _attribute:        u64,
    // CHAR16 FileName[] follows — not modelled here
}

// ─── Debug output ────────────────────────────────────────────────────────────

fn console_write(st: *mut efi::SystemTable, s: &str) {
    if st.is_null() {
        return;
    }

    let con_out = unsafe { (*st).con_out };
    if con_out.is_null() {
        return;
    }

    let mut buf = [0u16; 160];
    let mut i = 0usize;
    for b in s.bytes() {
        if i + 1 >= buf.len() {
            break;
        }
        buf[i] = b as u16;
        i += 1;
    }
    buf[i] = 0;

    unsafe {
        ((*con_out).output_string)(con_out, buf.as_mut_ptr() as *mut efi::Char16);
    }
}

fn console_hex64(st: *mut efi::SystemTable, val: u64) {
    let con_out = unsafe { (*st).con_out };
    if con_out.is_null() {
        return;
    }

    let mut buf = [0u16; 19];
    buf[0] = b'0' as u16;
    buf[1] = b'x' as u16;
    for i in 0..16usize {
        let shift = 60 - (i as u32 * 4);
        let nibble = ((val >> shift) & 0xF) as u8;
        buf[i + 2] = if nibble < 10 {
            (b'0' + nibble) as u16
        } else {
            (b'a' + nibble - 10) as u16
        };
    }
    buf[18] = 0;

    unsafe {
        ((*con_out).output_string)(con_out, buf.as_mut_ptr() as *mut efi::Char16);
    }
}

fn log(st: *mut efi::SystemTable, s: &str) {
    console_write(st, s);
    serial_write(s.as_bytes());
}

fn log_hex64(st: *mut efi::SystemTable, val: u64) {
    console_hex64(st, val);
    serial_hex64(val);
}

fn die(st: *mut efi::SystemTable, msg: &str, status: Status) -> ! {
    log(st, "\r\n[UEFI:ERR] ");
    log(st, msg);
    log(st, " status=");
    log_hex64(st, status.as_usize() as u64);
    log(st, "\r\nSystem halted before ExitBootServices.\r\n");

    loop {
        unsafe { core::arch::asm!("hlt"); }
    }
}

fn init_console(st: *mut efi::SystemTable) {
    if st.is_null() {
        return;
    }

    let con_out = unsafe { (*st).con_out };
    if con_out.is_null() {
        return;
    }

    unsafe {
        ((*con_out).clear_screen)(con_out);
        ((*con_out).enable_cursor)(con_out, false.into());
    }
}

fn serial_write(s: &[u8]) {
    for &b in s {
        unsafe {
            // Real PCs often have COM1 disabled. Never let serial debug block boot.
            for _ in 0..100_000u32 {
                let lsr: u8;
                core::arch::asm!(
                    "in al, dx",
                    in("dx") 0x3FDu16,
                    out("al") lsr,
                    options(nostack, nomem)
                );
                if lsr & 0x20 != 0 {
                    core::arch::asm!(
                        "out dx, al",
                        in("dx") 0x3F8u16,
                        in("al") b,
                        options(nostack, nomem)
                    );
                    break;
                }
            }
        }
    }
}

fn serial_hex64(val: u64) {
    for shift in [60u32, 56, 52, 48, 44, 40, 36, 32, 28, 24, 20, 16, 12, 8, 4, 0] {
        let nibble = ((val >> shift) & 0xF) as u8;
        let c = if nibble < 10 { b'0' + nibble } else { b'a' + nibble - 10 };
        serial_write(&[c]);
    }
}

unsafe fn emit_movabs_rax(buf: *mut u8, off: &mut usize, val: u64) {
    *buf.add(*off) = 0x48;
    *buf.add(*off + 1) = 0xB8;
    core::ptr::write_unaligned(buf.add(*off + 2) as *mut u64, val);
    *off += 10;
}

unsafe fn install_jump_trampoline(entry: u64) {
    let p = TRAMPOLINE as *mut u8;
    core::ptr::write_bytes(p, 0x90, 4096);

    let mut o = 0usize;

    // cli
    *p.add(o) = 0xFA;
    o += 1;

    // movabs rax, PML4; mov cr3, rax
    emit_movabs_rax(p, &mut o, PML4);
    *p.add(o) = 0x0F;
    *p.add(o + 1) = 0x22;
    *p.add(o + 2) = 0xD8;
    o += 3;

    // movabs rax, KERN_STACK; mov rsp, rax
    emit_movabs_rax(p, &mut o, KERN_STACK);
    *p.add(o) = 0x48;
    *p.add(o + 1) = 0x89;
    *p.add(o + 2) = 0xC4;
    o += 3;

    // movabs rax, entry; jmp rax
    emit_movabs_rax(p, &mut o, entry);
    *p.add(o) = 0xFF;
    *p.add(o + 1) = 0xE0;
}

fn framebuffer_bar(y0: usize, h: usize, color: u32) {
    let fb_base = unsafe { *(0x04E0 as *const u64) };
    if fb_base <= 0x0010_0000 {
        return;
    }

    let fb_width = unsafe { *(0x04E8 as *const u32) } as usize;
    let fb_height = unsafe { *(0x04EC as *const u32) } as usize;
    let fb_stride = unsafe { *(0x04F0 as *const u32) } as usize;
    let fb = fb_base as *mut u32;
    let y_end = (y0 + h).min(fb_height);

    for y in y0..y_end {
        for x in 0..fb_width {
            unsafe { *fb.add(y * fb_stride + x) = color; }
        }
    }
}

// ─── UEFI entry point ─────────────────────────────────────────────────────────

#[no_mangle]
pub extern "efiapi" fn efi_main(image: Handle, st: *mut efi::SystemTable) -> Status {
    let bs = unsafe { &*((*st).boot_services) };
    init_console(st);
    log(st, "[UEFI] AMoonOS loader started\r\n");

    // ── 1. Open kernel.elf from the boot device ──────────────────────────────

    // LoadedImage → device_handle (the ESP where BOOTX64.EFI lives)
    let mut li: *mut loaded_image::Protocol = core::ptr::null_mut();
    let r = unsafe {
        (bs.handle_protocol)(
            image,
            &loaded_image::PROTOCOL_GUID as *const _ as *mut efi::Guid,
            &mut li as *mut *mut _ as *mut *mut core::ffi::c_void,
        )
    };
    if r.is_error() { die(st, "LoadedImage protocol failed", r); }

    let dev = unsafe { (*li).device_handle };

    // SimpleFileSystem on that device
    let mut fs: *mut simple_file_system::Protocol = core::ptr::null_mut();
    let r = unsafe {
        (bs.handle_protocol)(
            dev,
            &simple_file_system::PROTOCOL_GUID as *const _ as *mut efi::Guid,
            &mut fs as *mut *mut _ as *mut *mut core::ffi::c_void,
        )
    };
    if r.is_error() { die(st, "SimpleFileSystem protocol failed", r); }

    // Open volume root
    let mut root: *mut file::Protocol = core::ptr::null_mut();
    let r = unsafe { ((*fs).open_volume)(fs, &mut root) };
    if r.is_error() { die(st, "open volume failed", r); }

    // \kernel.elf  (null-terminated UTF-16)
    let kname: [u16; 12] = [
        b'\\' as u16, b'k' as u16, b'e' as u16, b'r' as u16,
        b'n'  as u16, b'e' as u16, b'l' as u16, b'.' as u16,
        b'e'  as u16, b'l' as u16, b'f' as u16, 0,
    ];
    let mut kfh: *mut file::Protocol = core::ptr::null_mut();
    let r = unsafe {
        ((*root).open)(
            root,
            &mut kfh,
            kname.as_ptr() as *mut efi::Char16,
            file::MODE_READ,
            0,
        )
    };
    if r.is_error() { die(st, "open \\kernel.elf failed", r); }

    // GetInfo → file size
    let mut info_buf = [0u8; 256];
    let mut info_sz: usize = 256;
    let r = unsafe {
        ((*kfh).get_info)(
            kfh,
            &FILE_INFO_GUID as *const RawGuid as *mut efi::Guid,
            &mut info_sz,
            info_buf.as_mut_ptr() as *mut core::ffi::c_void,
        )
    };
    if r.is_error() { die(st, "kernel.elf GetInfo failed", r); }

    let file_sz = unsafe { (*(info_buf.as_ptr() as *const EfiFileInfo)).file_size } as usize;
    log(st, "[UEFI] kernel.elf found, size=");
    log_hex64(st, file_sz as u64);
    log(st, "\r\n");

    // Allocate a pool buffer and read the whole ELF
    let mut elf: *mut core::ffi::c_void = core::ptr::null_mut();
    let r = unsafe { (bs.allocate_pool)(MEM_LOADER_DATA, file_sz, &mut elf) };
    if r.is_error() { die(st, "allocate ELF read buffer failed", r); }

    let mut rd = file_sz;
    let r = unsafe { ((*kfh).read)(kfh, &mut rd, elf) };
    if r.is_error() { die(st, "read kernel.elf failed", r); }
    if rd != file_sz { die(st, "short read from kernel.elf", Status::LOAD_ERROR); }

    // ── 2. Parse ELF64 + load segments ───────────────────────────────────────

    if unsafe { *(elf as *const u32) } != ELF_MAGIC {
        die(st, "kernel.elf has invalid ELF magic", Status::LOAD_ERROR);
    }

    let eh    = unsafe { &*(elf as *const Elf64Ehdr) };
    let entry = eh.e_entry;
    let phoff = eh.e_phoff as usize;
    let phnum = eh.e_phnum as usize;
    let phesz = eh.e_phentsize as usize;

    let mut load_min = u64::MAX;
    let mut load_max = 0u64;
    for i in 0..phnum {
        let ph = unsafe { &*((elf as usize + phoff + i * phesz) as *const Elf64Phdr) };
        if ph.p_type != PT_LOAD || ph.p_memsz == 0 {
            continue;
        }

        let start = ph.p_paddr & !0xFFF;
        let end = (ph.p_paddr + ph.p_memsz + 0xFFF) & !0xFFF;
        if start < load_min {
            load_min = start;
        }
        if end > load_max {
            load_max = end;
        }
    }

    if load_min == u64::MAX || load_max <= load_min {
        die(st, "kernel.elf has no loadable segments", Status::LOAD_ERROR);
    }

    let load_pages = ((load_max - load_min) / 4096) as usize;
    let mut load_base: PhysicalAddress = load_min;
    let r = unsafe { (bs.allocate_pages)(ALLOC_ADDRESS, MEM_LOADER_DATA, load_pages, &mut load_base) };
    if r.is_error() || load_base != load_min {
        die(st, "allocate kernel image range failed", r);
    }

    for i in 0..phnum {
        let ph = unsafe { &*((elf as usize + phoff + i * phesz) as *const Elf64Phdr) };
        if ph.p_type != PT_LOAD || ph.p_memsz == 0 { continue; }

        let paddr  = ph.p_paddr;
        let memsz  = ph.p_memsz  as usize;
        let filesz = ph.p_filesz as usize;
        let foff   = ph.p_offset as usize;

        // Zero BSS portion, then copy initialised data
        unsafe {
            core::ptr::write_bytes(paddr as *mut u8, 0, memsz);
            if filesz > 0 {
                core::ptr::copy_nonoverlapping(
                    (elf as usize + foff) as *const u8,
                    paddr as *mut u8,
                    filesz,
                );
            }
        }
    }

    log(st, "[UEFI] ELF segments loaded\r\n");

    // ── 2.25. Load first real boot driver module from boot media ─────────────
    // Kernel imports this into ramfs as demo.adrv. If it is missing, boot still
    // continues; dynamic driver tests will simply have no external module.
    unsafe {
        *BOOT_ADRV_BASE_ADDR = 0;
        *BOOT_ADRV_LEN_ADDR = 0;
    }
    {
        let dname: [u16; 19] = [
            b'\\' as u16, b'd' as u16, b'r' as u16, b'i' as u16,
            b'v'  as u16, b'e' as u16, b'r' as u16, b's' as u16,
            b'\\' as u16, b'd' as u16, b'e' as u16, b'm' as u16,
            b'o'  as u16, b'.' as u16, b'a' as u16, b'd' as u16,
            b'r'  as u16, b'v' as u16, 0,
        ];
        let mut dfh: *mut file::Protocol = core::ptr::null_mut();
        let r = unsafe {
            ((*root).open)(
                root,
                &mut dfh,
                dname.as_ptr() as *mut efi::Char16,
                file::MODE_READ,
                0,
            )
        };
        if r.is_error() {
            log(st, "[UEFI] no \\drivers\\demo.adrv module\r\n");
        } else {
            let mut dinfo_buf = [0u8; 256];
            let mut dinfo_sz: usize = 256;
            let r = unsafe {
                ((*dfh).get_info)(
                    dfh,
                    &FILE_INFO_GUID as *const RawGuid as *mut efi::Guid,
                    &mut dinfo_sz,
                    dinfo_buf.as_mut_ptr() as *mut core::ffi::c_void,
                )
            };
            if r.is_error() {
                log(st, "[UEFI] demo.adrv GetInfo failed\r\n");
            } else {
                let module_sz = unsafe { (*(dinfo_buf.as_ptr() as *const EfiFileInfo)).file_size } as usize;
                if module_sz == 0 || module_sz > BOOT_ADRV_MAX {
                    log(st, "[UEFI] demo.adrv size unsupported\r\n");
                } else {
                    let pages = (module_sz + 4095) / 4096;
                    let mut module_base: PhysicalAddress = BOOT_ADRV_BASE;
                    let r = unsafe { (bs.allocate_pages)(ALLOC_ADDRESS, MEM_LOADER_DATA, pages, &mut module_base) };
                    if r.is_error() || module_base != BOOT_ADRV_BASE {
                        log(st, "[UEFI] demo.adrv fixed allocation failed\r\n");
                    } else {
                        unsafe { core::ptr::write_bytes(module_base as *mut u8, 0, pages * 4096); }
                        let mut rd = module_sz;
                        let r = unsafe { ((*dfh).read)(dfh, &mut rd, module_base as *mut core::ffi::c_void) };
                        if r.is_error() || rd != module_sz {
                            log(st, "[UEFI] demo.adrv read failed\r\n");
                        } else {
                            unsafe {
                                *BOOT_ADRV_BASE_ADDR = module_base;
                                *BOOT_ADRV_LEN_ADDR = module_sz as u32;
                            }
                            log(st, "[UEFI] demo.adrv loaded, size=");
                            log_hex64(st, module_sz as u64);
                            log(st, "\r\n");
                        }
                    }
                }
            }
        }
    }

    // ── 2.5. Query GOP framebuffer and store info for kernel ──────────────────
    // Kernel reads this from 0x04E0 to decide whether to use GOP or VGA text.
    // Layout: [u64 fb_base][u32 width][u32 height][u32 stride][u32 pf]
    {
        let mut gop: *mut graphics_output::Protocol = core::ptr::null_mut();
        let gop_r = unsafe {
            (bs.locate_protocol)(
                &graphics_output::PROTOCOL_GUID as *const _ as *mut efi::Guid,
                core::ptr::null_mut(),
                &mut gop as *mut *mut _ as *mut *mut core::ffi::c_void,
            )
        };
        if !gop_r.is_error() && !gop.is_null() {
            let mode = unsafe { &*(*gop).mode };
            let info = unsafe { &*mode.info };
            let fb_base = mode.frame_buffer_base;
            let fb_w    = info.horizontal_resolution;
            let fb_h    = info.vertical_resolution;
            let fb_str  = info.pixels_per_scan_line;
            let fb_pf   = info.pixel_format as u32;
            unsafe {
                *(0x04E0 as *mut u64) = fb_base;
                *(0x04E8 as *mut u32) = fb_w;
                *(0x04EC as *mut u32) = fb_h;
                *(0x04F0 as *mut u32) = fb_str;
                *(0x04F4 as *mut u32) = fb_pf;
            }
            log(st, "[UEFI] GOP fb_base=");
            log_hex64(st, fb_base);
            log(st, " ");
            log_hex64(st, fb_w as u64);
            log(st, "x");
            log_hex64(st, fb_h as u64);
            log(st, " pf=");
            log_hex64(st, fb_pf as u64);
            log(st, "\r\n");
        } else {
            // Signal to kernel: no GOP, fall back to VGA text mode
            unsafe { *(0x04E0 as *mut u64) = 0; }
            log(st, "[UEFI] No GOP found; kernel display may be blank\r\n");
        }
    }

    // ── 3. Build identity page tables at 0x70000 ─────────────────────────────
    // Base: 6 pages: PML4(0x70000), PDPT(0x71000), PD0–PD3(0x72000–0x75000)
    //   → identity maps 0–4 GB.
    // If framebuffer is above 4 GB, allocate one extra PD at 0x76000 and wire
    // the matching PDPT entry so we can write to the framebuffer.

    let fb_base_for_pt = unsafe { *(0x04E0 as *const u64) };

    let mut pt: PhysicalAddress = PML4;
    unsafe {
        let r = (bs.allocate_pages)(ALLOC_ADDRESS, MEM_LOADER_DATA, 6, &mut pt);
        if r.is_error() || pt != PML4 {
            die(st, "allocate fixed page tables failed", r);
        }
        core::ptr::write_bytes(PML4 as *mut u8, 0, 6 * 4096);

        let mut stack: PhysicalAddress = KERN_STACK_BASE;
        let r = (bs.allocate_pages)(ALLOC_ADDRESS, MEM_LOADER_DATA, KERN_STACK_PAGES, &mut stack);
        if r.is_error() || stack != KERN_STACK_BASE {
            die(st, "allocate fixed kernel stack failed", r);
        }

        let mut trampoline: PhysicalAddress = TRAMPOLINE;
        let r = (bs.allocate_pages)(ALLOC_ADDRESS, MEM_LOADER_DATA, 1, &mut trampoline);
        if r.is_error() || trampoline != TRAMPOLINE {
            die(st, "allocate fixed jump trampoline failed", r);
        }
        install_jump_trampoline(entry);

        *(PML4 as *mut u64) = PDPT | 0x03;  // PML4[0] → PDPT

        // PDPT[0..3] → PD0..PD3 (each covers 1 GB)
        let pdpt = PDPT as *mut u64;
        *pdpt.add(0) = PD0 | 0x03;
        *pdpt.add(1) = PD1 | 0x03;
        *pdpt.add(2) = PD2 | 0x03;
        *pdpt.add(3) = PD3 | 0x03;

        // Fill each PD: 512 × 2 MB huge pages
        for gi in 0u64..4 {
            let pd = (PD0 + gi * 4096) as *mut u64;
            for i in 0u64..512 {
                *pd.add(i as usize) = ((gi * 512 + i) << 21) | 0x83;
            }
        }

        // If framebuffer is above 4 GB, map the 1 GB region(s) it resides in.
        // Each PDPT entry covers 1 GB (2^30). We only need to map the 1 GB
        // region containing fb_base — framebuffers are a few MB, never cross
        // a 1 GB boundary. Only handle the first PML4 slot (0–512 GB).
        if fb_base_for_pt >= 0x1_0000_0000 {
            let pdpt_idx = (fb_base_for_pt >> 30) as usize;
            if pdpt_idx < 512 {
                const PD_EXTRA: u64 = 0x76000;
                let mut pd_pa: PhysicalAddress = PD_EXTRA;
                let r = (bs.allocate_pages)(ALLOC_ADDRESS, MEM_LOADER_DATA, 1, &mut pd_pa);
                if r.is_error() || pd_pa != PD_EXTRA {
                    die(st, "allocate framebuffer page table failed", r);
                }
                core::ptr::write_bytes(PD_EXTRA as *mut u8, 0, 4096);

                // 512 × 2 MB huge pages covering this 1 GB region
                let base_idx = pdpt_idx as u64 * 512;
                let pd = PD_EXTRA as *mut u64;
                for i in 0u64..512 {
                    *pd.add(i as usize) = ((base_idx + i) << 21) | 0x83;
                }

                *pdpt.add(pdpt_idx) = PD_EXTRA | 0x03;
                log(st, "[UEFI] PT extended for FB above 4GB, pdpt[");
                log_hex64(st, pdpt_idx as u64);
                log(st, "]\r\n");
            }
        }
    }

    // ── 4. Get UEFI memory map + convert to E820 ─────────────────────────────

    log(st, "[UEFI] preparing ExitBootServices\r\n");

    let mut map_sz: usize  = 0;
    let mut map_key: usize = 0;
    let mut dsz: usize     = 0;
    let mut dver: u32      = 0;

    // First call → get required size
    unsafe {
        (bs.get_memory_map)(
            &mut map_sz, core::ptr::null_mut(),
            &mut map_key, &mut dsz, &mut dver,
        );
    }
    map_sz += 8 * dsz; // headroom — AllocatePool will grow the map slightly

    let mut mbuf: *mut core::ffi::c_void = core::ptr::null_mut();
    let r = unsafe { (bs.allocate_pool)(MEM_LOADER_DATA, map_sz, &mut mbuf) };
    if r.is_error() { die(st, "allocate memory map buffer failed", r); }

    let r = unsafe {
        (bs.get_memory_map)(
            &mut map_sz,
            mbuf as *mut efi::MemoryDescriptor,
            &mut map_key,
            &mut dsz,
            &mut dver,
        )
    };
    if r.is_error() { die(st, "get memory map failed", r); }

    // Convert to E820 (BootServices memory becomes usable after ExitBootServices)
    let n = map_sz / dsz;
    let mut cnt: u16 = 0;
    for i in 0..n {
        let d = unsafe { &*((mbuf as usize + i * dsz) as *const efi::MemoryDescriptor) };
        let t: u32 = match d.r#type {
            1 | 2 | 3 | 4 | 7 => 1, // usable (Loader*, BootServices*, Conventional)
            9                  => 3, // ACPI reclaimable
            10                 => 4, // ACPI NVS
            _                  => 2, // reserved
        };
        unsafe {
            let e = &mut *((E820_BASE + cnt as usize * 24) as *mut E820Entry);
            e.base       = d.physical_start;
            e.length     = d.number_of_pages * 4096;
            e.entry_type = t;
            e.acpi_attrs = 1;
        }
        cnt += 1;
        if cnt >= E820_LIMIT { break; }
    }
    unsafe { *E820_COUNT_ADDR = cnt; }

    // ── 5. Exit boot services ─────────────────────────────────────────────────

    let r = unsafe { (bs.exit_boot_services)(image, map_key) };
    if r.is_error() {
        // map_key may have changed; fetch map again with the same buffer
        let r2 = unsafe {
            (bs.get_memory_map)(
                &mut map_sz, mbuf as *mut efi::MemoryDescriptor,
                &mut map_key, &mut dsz, &mut dver,
            )
        };
        if r2.is_error() { die(st, "refresh memory map after ExitBootServices failed", r2); }
        let r3 = unsafe { (bs.exit_boot_services)(image, map_key) };
        if r3.is_error() { die(st, "ExitBootServices failed", r3); }
    }

    framebuffer_bar(112, 6, 0x0000_FF00);
    serial_write(b"[UEFI] Jumping to kernel _start via low trampoline\r\n");
    // ── 6. Switch to kernel page tables and jump ──────────────────────────────
    // No UEFI calls past this point.
    // UEFI is already in 64-bit long mode. Jump to low identity-mapped code
    // before swapping CR3 because firmware may load this EFI app above 4 GB.

    unsafe {
        core::arch::asm!(
            "jmp {trampoline}",
            trampoline = in(reg) TRAMPOLINE,
            options(noreturn),
        );
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop { unsafe { core::arch::asm!("hlt"); } }
}
