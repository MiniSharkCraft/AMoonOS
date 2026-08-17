# ============================================================================
# AMoonOS - Build System
# ============================================================================
# Usage:
#   make          - Build everything
#   make run      - Build and run in QEMU
#   make debug    - Build and run in QEMU with GDB server
#   make clean    - Clean all build artifacts
# ============================================================================

# Tools
ASM      = nasm
OBJCOPY  = objcopy
QEMU     = qemu-system-x86_64

# Paths
BOOT_SRC   = bootloader/boot.asm
KERN_DIR   = kernel
UEFI_DIR   = uefi_loader
BUILD      = build
TOOLS      = tools
DRIVER_BUILD = $(BUILD)/drivers

# Outputs
BOOT_BIN   = $(BUILD)/boot.bin
KERNEL_ELF = $(KERN_DIR)/target/x86_64-amoonos/release/amoonos-kernel
KERNEL_BIN = $(BUILD)/kernel.bin
OS_IMG     = $(BUILD)/amoonos.img
UEFI_EFI   = $(UEFI_DIR)/target/x86_64-unknown-uefi/release/uefi-loader.efi
DEMO_ADRV  = $(DRIVER_BUILD)/demo.adrv

# Rust build flags
CARGO_FLAGS = --target x86_64-amoonos.json --release
export RUSTFLAGS = -C link-arg=-Tlinker.ld

# ============================================================================
# Targets
# ============================================================================

.PHONY: all run run-uefi debug clean kernel uefi drivers iso flash

all: $(OS_IMG)
	@echo ""
	@echo "  =========================================="
	@echo "  AMoonOS built successfully!"
	@echo "  Image: $(OS_IMG)"
	@echo "  =========================================="
	@echo ""

# ---- Build OS disk image ----
$(OS_IMG): $(BOOT_BIN) $(KERNEL_BIN)
	@echo "[IMG ] Creating disk image..."
	@cat $(BOOT_BIN) $(KERNEL_BIN) > $(OS_IMG)
	@# Pad to at least 1.44MB floppy size
	@truncate -s 1440K $(OS_IMG)

# ---- Assemble bootloader ----
$(BOOT_BIN): $(BOOT_SRC) | $(BUILD)
	@echo "[ASM ] Assembling bootloader..."
	$(ASM) -f bin $(BOOT_SRC) -o $(BOOT_BIN)

# ---- Build Rust kernel ----
$(KERNEL_BIN): kernel | $(BUILD)
	@echo "[COPY] Extracting flat binary from ELF..."
	$(OBJCOPY) -O binary $(KERNEL_ELF) $(KERNEL_BIN)

kernel:
	@echo "[RUST] Building kernel..."
	cd $(KERN_DIR) && cargo build $(CARGO_FLAGS)

uefi:
	@echo "[UEFI] Building UEFI bootloader..."
	cd $(UEFI_DIR) && cargo build -Z build-std=core --release

drivers: $(DEMO_ADRV)

$(DEMO_ADRV): $(TOOLS)/mkadrv.py | $(BUILD)
	@echo "[ADRV] Building demo driver..."
	@python3 $(TOOLS)/mkadrv.py --type usb --entry demo_init --flags 0x1 $(DEMO_ADRV)

# ---- Create build dir ----
$(BUILD):
	@mkdir -p $(BUILD)

# ---- Run in QEMU ----
run: $(OS_IMG)
	@echo "[QEMU] Launching AMoonOS..."
	$(QEMU) -drive format=raw,file=$(OS_IMG),index=0,media=disk -m 128M -monitor stdio

# ---- Run ISO in QEMU with UEFI (OVMF) ----
OVMF = /usr/share/edk2/x64/OVMF.4m.fd
run-uefi: iso
	@echo "[QEMU] Launching AMoonOS ISO with UEFI (OVMF)..."
	$(QEMU) \
		-bios $(OVMF) \
		-cdrom $(BUILD)/amoonos.iso \
		-m 128M \
		-monitor stdio

# ---- Run with GDB debug server ----
debug: $(OS_IMG)
	@echo "[QEMU] Launching AMoonOS with GDB server on :1234..."
	$(QEMU) -drive format=raw,file=$(OS_IMG),index=0,media=disk -m 128M -s -S -monitor stdio

# ---- Build UEFI-bootable ISO (Ventoy-compatible) ----
# Requires: sudo pacman -S xorriso mtools
#
# Layout:
#   efi.img  (FAT32)
#     EFI/BOOT/BOOTX64.EFI   ← UEFI loader (uefi_loader crate)
#     kernel.elf              ← kernel ELF (loaded by UEFI loader)
#
#   amoonos.iso  (ISO 9660 + El Torito EFI boot)
#     EFI/BOOT/efi.img        ← El Torito boot image
#
# Boot flow: Ventoy UEFI → mounts ISO → El Torito EFI entry → efi.img →
#            BOOTX64.EFI → loads kernel.elf → ExitBootServices → _start
iso: kernel uefi drivers
	@echo "[ISO ] Building UEFI ISO..."
	@rm -rf $(BUILD)/isoroot $(BUILD)/efi.img
	@mkdir -p $(BUILD)/isoroot/EFI/BOOT $(BUILD)/isoroot/drivers

	@echo "[ISO ] Creating EFI system partition image..."
	@dd if=/dev/zero of=$(BUILD)/efi.img bs=1M count=32 2>/dev/null
	@mkfs.fat -n AMOONOS $(BUILD)/efi.img
	@mmd  -i $(BUILD)/efi.img ::/EFI ::/EFI/BOOT ::/drivers
	@mcopy -i $(BUILD)/efi.img $(UEFI_EFI) ::/EFI/BOOT/BOOTX64.EFI
	@mcopy -i $(BUILD)/efi.img $(KERNEL_ELF) ::/kernel.elf
	@mcopy -i $(BUILD)/efi.img $(DEMO_ADRV) ::/drivers/demo.adrv

	@cp $(BUILD)/efi.img $(BUILD)/isoroot/EFI/BOOT/efi.img
	@cp $(UEFI_EFI) $(BUILD)/isoroot/EFI/BOOT/BOOTX64.EFI
	@cp $(KERNEL_ELF) $(BUILD)/isoroot/kernel.elf
	@cp $(DEMO_ADRV) $(BUILD)/isoroot/drivers/demo.adrv

	@echo "[ISO ] Building ISO with El Torito EFI boot..."
	@xorriso -as mkisofs \
		-iso-level 3 \
		-full-iso9660-filenames \
		-o $(BUILD)/amoonos.iso \
		-e EFI/BOOT/efi.img \
		-no-emul-boot \
		$(BUILD)/isoroot 2>/dev/null
	@echo ""
	@echo "  [ISO ] Done: $(BUILD)/amoonos.iso"
	@echo "  [ADRV] Demo: $(DEMO_ADRV)"
	@echo "  [ISO ] Copy to Ventoy USB:"
	@echo "         cp $(BUILD)/amoonos.iso /path/to/ventoy/"
	@echo ""

# ---- Flash to USB (real hardware) ----
# Usage: make flash DRIVE=/dev/sdX   (tìm drive: lsblk)
flash: $(OS_IMG)
	@if [ -z "$(DRIVE)" ]; then \
		echo "Usage: make flash DRIVE=/dev/sdX"; \
		echo "Tim drive voi: lsblk"; \
		exit 1; \
	fi
	@echo "[FLASH] Ghi AMoonOS vao $(DRIVE) ..."
	sudo dd if=$(OS_IMG) of=$(DRIVE) bs=512 conv=notrunc status=progress
	sudo sync
	@echo "[FLASH] Xong. Boot tu $(DRIVE) voi Legacy/CSM mode."

# ---- Clean ----
clean:
	@echo "[CLN ] Cleaning build artifacts..."
	rm -rf $(BUILD)
	cd $(KERN_DIR) && cargo clean
	@echo "[CLN ] Done."
