# 🌙 AMoonOS

> **A bare-metal, freestanding 64-bit operating system kernel written in Assembly and Rust (`no_std`).**  
> *The moon rises.*

---

## 📌 Overview

**AMoonOS** is a hobby operating system developed from scratch to explore low-level system programming, bare-metal hardware bring-up, and 64-bit OS development in Rust.

It features a dual-boot architecture supporting both legacy **BIOS (16-bit MBR $\to$ 32-bit PM $\to$ 64-bit Long Mode)** and modern **UEFI (Native 64-bit EFI Loader)** with GOP framebuffer support, PCI scanning, xHCI USB host controller driver, PS/2 & USB keyboard input, in-memory RAM filesystem, a 2D graphics engine, an in-kernel bytecode compiler & virtual machine (AMoon Language), and an interactive shell.

- **Current Version:** `v0.1.0`
- **Architecture:** `x86_64` (custom bare-metal target)
- **Language:** Rust 2021 (`no_std`, `no_main`) + x86 Assembly (NASM)
- **License:** MIT

---

## 🚀 Key Implemented Features

### 1. Dual Bootloader Architecture
- **BIOS Boot Path (`bootloader/boot.asm`):** Hand-written 512-byte Stage 1 MBR bootloader in x86 Assembly. Handles A20 line gating (Fast A20 & 8042 fallback), INT 15h E820 memory detection, INT 13h LBA disk reading, switches to 32-bit Protected Mode, and transitions to 64-bit Long Mode via PAE page tables in `trampoline.asm`.
- **UEFI Boot Path (`uefi_loader/`):** Standalone UEFI Application (`BOOTX64.EFI`) built with `r-efi`. Loads `\kernel.elf`, parses ELF64 `PT_LOAD` segments, queries UEFI Graphics Output Protocol (GOP), translates UEFI memory descriptors to E820 format for the kernel PMM, sets up identity page tables, exits boot services, and jumps directly to 64-bit `_start`.
- **Ventoy & Real Hardware Compatible:** Produces hybrid bootable ISO images with El Torito EFI boot partitions.

### 2. Core Kernel Subsystems
- **Physical Memory Manager (PMM):** Page-frame bitmap allocator managing 4KB physical pages based on the BIOS/UEFI E820 memory map.
- **Global Heap Allocator:** First-fit linked list memory allocator managing a 4MB heap region backed by PMM, powering Rust's `alloc` crate (`Vec`, `String`, `Box`).
- **Interrupt Handling (IDT & PIC):** 64-bit Interrupt Descriptor Table with 256 gates. Remaps legacy dual PIC 8259 (`0x20`/`0x28`), dynamically matches code segment selector (`CS`), and handles CPU exceptions (`#DE`, `#UD`, `#DF`, `#GP`, `#PF`) and hardware IRQs (Timer IRQ0, Keyboard IRQ1).
- **Dual Display Subsystem:**
  - **VGA Text Mode:** Standard $80 \times 25$ text console at `0xB8000` with 16 CGA colors.
  - **UEFI GOP Framebuffer Text:** Pixel-based font renderer using `font8x8` scaled to $16 \times 16$ pixel character cells, with automatic horizontal/vertical resolution detection and screen scrolling.

### 3. Drivers & Hardware Bring-Up
- **PCI Bus Scanner:** Scans buses 0–255 using legacy PCI configuration I/O ports (`0xCF8`/`0xCFC`) to discover connected devices and read 32-bit/64-bit MMIO Base Address Registers (BARs).
- **xHCI USB Host Controller:** Probes xHCI controllers, maps MMIO registers, performs BIOS-to-OS ownership handoff, sets up Command Ring, Event Ring, DCBAA, and Scratchpad buffers.
- **USB HID Keyboard Driver:** Initializes USB keyboards via xHCI control transfers (Address Device, Get Descriptor, Set Configuration, Set Boot Protocol) and polls Endpoint 1 Interrupt TRBs for 8-byte HID input reports.
- **PS/2 Keyboard Driver:** 8042 controller initialization with Scan Code Set 1 translation, Shift/Caps Lock tracking, circular keypress buffer, and fallback polling mode.
- **Serial Debugging (COM1):** Non-blocking polling UART serial output at `0x3F8` with timeout protection for real hardware without legacy COM ports.

### 4. Storage & Filesystem
- **RAMFS:** Early in-memory filesystem with support for creating, reading, writing, and deleting files (up to 16 files, 1KB per file). Preloaded with `readme.txt`, `hello.amc`, and boot driver modules.

### 5. Graphics Engine (AGfx)
- **VGA Mode 13h & GOP 2D Canvas:** $320 \times 200$ graphics engine with 256-color palette.
- **Primitives:** Point plotting (`put_pixel`), Bresenham lines, outline/filled rectangles, Midpoint circles, filled circles, and bitmap font rendering.
- **Interactive Mode:** Canvas mode with cursor navigation and demo rendering scenes.

### 6. Embedded Language & Virtual Machine (ACom & AMvm)
- **ACom Compiler:** In-kernel compiler that compiles AMoon Language (`.amc`) source code into custom stack-based bytecode.
- **AMvm Virtual Machine:** 256-entry operand stack, 26 variable registers (`a`–`z`), 8-level call stack, arithmetic operations, loops, conditionals, and color formatting.

---

## 🏛️ Architecture

```text
┌─────────────────────────────────────────────────────────────┐
│                 AMoonOS 64-bit Architecture                 │
├──────────────────────────────┬──────────────────────────────┤
│ BIOS Boot Path (Legacy/CSM)  │ UEFI Boot Path (Native x86)  │
│ • boot.asm (MBR Stage 1)     │ • uefi_loader (BOOTX64.EFI)  │
│ • Real Mode -> A20 -> E820   │ • ELF64 PT_LOAD Parser       │
│ • Protected Mode (32-bit)    │ • GOP Framebuffer Detection  │
│ • trampoline.asm (Long Mode) │ • ExitBootServices & Jump    │
├──────────────────────────────┴──────────────────────────────┤
│                  Kernel Entry Point (_start)                │
├─────────────────────────────────────────────────────────────┤
│ Core Engine & Subsystems:                                   │
│ • PMM (Bitmap Allocator)     • Heap (4MB First-Fit)         │
│ • IDT (256-entry 64-bit)     • PIC 8259 Remap               │
│ • Dual Display (VGA/GOP)     • PCI Scanner (0xCF8/0xCFC)    │
│ • xHCI USB Driver (HID Kbd)  • PS/2 Keyboard Driver (8042)  │
│ • RAMFS (In-memory Storage)  • AGfx Graphics (320x200 256c) │
│ • ACom Compiler & AMvm       • Interactive Kernel Shell     │
└─────────────────────────────────────────────────────────────┘
```

---

## 📂 Project Structure

```text
AMoonOS/
├── Makefile                    # Build system (image, ISO, QEMU, clean)
├── README.md                   # Project documentation
├── LICENSE                     # MIT License
├── AGENTS.md                   # Repository guidelines
├── bootloader/
│   └── boot.asm                # BIOS Stage 1 bootloader (16-bit ASM, 512 bytes)
├── uefi_loader/                # UEFI bootloader crate (x86_64-unknown-uefi)
│   ├── Cargo.toml              # UEFI dependencies (r-efi)
│   └── src/
│       └── main.rs             # UEFI entry, ELF loader, GOP, E820 translation
├── kernel/                     # Kernel crate (no_std, freestanding)
│   ├── Cargo.toml              # Kernel package config
│   ├── build.rs                # Compiles trampoline.asm with NASM
│   ├── linker.ld               # Kernel memory layout (base 0x10000)
│   ├── x86_64-amoonos.json     # Custom x86_64 target specification
│   ├── rust-toolchain.toml     # Rust nightly toolchain configuration
│   └── src/
│       ├── main.rs             # Entry point (_start) & boot orchestrator
│       ├── trampoline.asm      # 32-bit to 64-bit Long Mode bootstrap
│       ├── idt.rs              # 64-bit IDT, PIC remapping, and ISR stubs
│       ├── pmm.rs              # Physical Memory Manager (Bitmap allocator)
│       ├── heap.rs             # First-fit heap allocator (GlobalAlloc)
│       ├── vga.rs              # Dual VGA text mode & GOP text renderer
│       ├── keyboard.rs         # PS/2 controller driver & ASCII buffer
│       ├── port.rs             # Inline assembly for x86 port I/O
│       ├── shell.rs            # Interactive kernel command-line shell
│       ├── fs.rs               # Early in-memory RAM filesystem
│       ├── atask.rs            # TUI system monitor dashboard
│       ├── agfx.rs             # 2D graphics engine (VGA Mode 13h & GOP)
│       ├── acom.rs             # AMoon scripting language compiler
│       ├── amvm.rs             # AMoon bytecode virtual machine
│       ├── adrv.rs             # Driver container format parser & loader
│       └── drivers/
│           ├── mod.rs          # Driver manager
│           ├── pci.rs          # PCI configuration space scanner
│           └── xhci.rs         # xHCI host controller & USB HID keyboard
└── tools/
    └── mkadrv.py               # Utility to generate .adrv driver containers
```

---

## 🛠️ Prerequisites & Installation

### Arch Linux / CachyOS / Manjaro
```bash
sudo pacman -S nasm qemu-full binutils xorriso mtools dosfstools
rustup toolchain install nightly
rustup component add rust-src llvm-tools-preview --toolchain nightly
```

### Ubuntu / Debian
```bash
sudo apt update
sudo apt install nasm qemu-system-x86 binutils xorriso mtools dosfstools ovmf
rustup toolchain install nightly
rustup component add rust-src llvm-tools-preview --toolchain nightly
```

---

## 🔨 Build & Run

### 1. Build BIOS Raw Disk Image
```bash
make
```
Generates `build/amoonos.img` (MBR boot sector + flat 64-bit kernel binary).

### 2. Run in QEMU (BIOS Mode)
```bash
make run
```

### 3. Build Bootable UEFI ISO (Ventoy & Real Hardware)
```bash
make iso
```
Generates `build/amoonos.iso` containing the FAT32 EFI partition with `BOOTX64.EFI`, `kernel.elf`, and preloaded driver assets.

### 4. Run in QEMU with UEFI (OVMF)
```bash
make run-uefi
```

### 5. Debug with GDB
```bash
make debug
# In another terminal:
gdb -ex "target remote :1234" -ex "symbol-file kernel/target/x86_64-amoonos/release/amoonos-kernel"
```

### 6. Flash to USB Drive (Real Hardware - Legacy/CSM)
```bash
# Identify your USB drive with `lsblk` first!
make flash DRIVE=/dev/sdX
```
*Alternatively, copy `build/amoonos.iso` directly onto a Ventoy USB drive for instant UEFI booting on modern PCs.*

---

## 💻 Shell Commands

When AMoonOS boots, it drops directly into the kernel shell:

| Command | Description |
|---|---|
| `help` | Display list of available commands |
| `clear` / `cls` | Clear screen buffer |
| `about` | Display system and author information |
| `echo <text>` | Print text to screen |
| `moon` | Render moon ASCII art |
| `status` | Print system status (VGA/GOP, PMM, Heap, RAMFS, PCI, xHCI) |
| `usb` / `xhci` | Inspect raw xHCI ports and link status |
| `scan` | Rescan xHCI controller ports |
| `rst <port>` | Issue port reset on a specific xHCI port |
| `kbd` | Initialize USB HID keyboard on active xHCI port |
| `color <0-15>` | Change active console foreground color |
| `ls` / `dir` | List files in RAMFS |
| `cat <file>` | Display content of a file |
| `write <f> <t>`| Write text data to a RAMFS file |
| `touch <file>` | Create an empty file |
| `rm <file>` | Remove a file from RAMFS |
| `adrv` | Manage `.adrv` dynamic driver container packages |
| `atask` / `top` | Launch btop-style TUI system monitor |
| `edit` | Open interactive line editor for AMoon source code |
| `run <code>` | Compile and execute AMoon code inline |
| `demo` | Run the preloaded AMoon demonstration script |
| `gfx` | Launch interactive $320 \times 200$ graphics mode canvas |
| `reboot` | Reboot machine |

---

## 🔮 Project Roadmap

- [x] Hand-crafted BIOS Stage 1 Bootloader (Real Mode $\to$ Protected Mode)
- [x] Long Mode (64-bit) Transition Trampoline & Identity Paging
- [x] UEFI Standalone Loader (`BOOTX64.EFI`) with ELF64 loader & GOP detection
- [x] Dual-mode VGA text mode ($80 \times 25$) and GOP text console
- [x] Physical Memory Manager (Bitmap Allocator over E820 map)
- [x] Global Heap Allocator (First-Fit 4MB region)
- [x] 64-bit IDT, PIC remapping, and Exception handling
- [x] PS/2 keyboard driver with circular input buffer
- [x] PCI configuration space scanner
- [x] xHCI USB controller driver with TRB rings and HID boot keyboard support
- [x] In-memory RAM filesystem (RAMFS)
- [x] 2D Graphics Canvas Engine (VGA Mode 13h & GOP)
- [x] In-kernel Bytecode Compiler (ACom) and Virtual Machine (AMvm)
- [ ] Task State Segment (TSS) & Interrupt Stack Table (IST) for Double Faults
- [ ] Dynamic 4-level Virtual Memory & Page Table Manager
- [ ] Programmable Interval Timer (PIT) / APIC Timer hardware ticks
- [ ] AHCI SATA / NVMe Storage Controller Drivers
- [ ] Virtual File System (VFS) with FAT32 partition mounting
- [ ] Preemptive Multitasking & Round-Robin Task Scheduler
- [ ] Hardware `syscall`/`sysret` interface & Ring 3 Userspace isolation

---

## ⚠️ Known Limitations

1. **Monolithic Ring 0 Execution:** AMoonOS currently runs exclusively in kernel mode (Ring 0, CPL = 0). Userspace isolation and hardware syscalls are not yet implemented.
2. **Volatile Storage:** Files created in RAMFS are stored in volatile memory and do not persist across reboots until AHCI/FAT32 drivers are added.
3. **BIOS Kernel Load Budget:** The BIOS bootloader is currently configured to load up to 224 sectors (112 KB) from disk. For larger kernels, UEFI boot via ISO is recommended.
4. **Single-Core (BSP):** Symmetric Multiprocessing (SMP) is not yet active; execution runs on the Bootstrap Processor.

---

## 🤝 Contributing

Contributions, bug reports, and hardware compatibility tests are welcome!
1. Fork the repository
2. Create your feature branch (`git checkout -b feature/kernel-enhancement`)
3. Commit your changes (`git commit -m 'feat: add hardware feature'`)
4. Push to the branch (`git push origin feature/kernel-enhancement`)
5. Open a Pull Request

---

## 📜 License

This project is licensed under the **MIT License** — see the [LICENSE](LICENSE) file for details.

---

*Built with 🌙 and lots of `hlt` instructions by CongMC.*
