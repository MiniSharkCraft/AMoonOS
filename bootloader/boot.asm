; ============================================================================
; AMoonOS - Stage 1 Bootloader
; ============================================================================
; Loaded by BIOS at 0x7C00 (Real Mode, 16-bit)
; Responsibilities:
;   1. Setup segments & stack
;   2. Print boot splash
;   3. Load Stage 2 / Kernel from disk
;   4. Enable A20 line
;   5. Switch to Protected Mode (32-bit)
;   6. Jump to Rust kernel at 0x10000
; ============================================================================

[BITS 16]
[ORG 0x7C00]

KERNEL_LOAD_SEG   equ 0x1000       ; Segment 0x1000 = physical 0x10000
KERNEL_LOAD_SEG2  equ 0x2000       ; Segment 0x2000 = physical 0x20000
KERNEL_LOAD_OFF   equ 0x0000
KERNEL_SECTORS_1  equ 128          ; Pass 1: 128 sectors (64KB) → 0x10000
KERNEL_SECTORS_2  equ 96           ; Pass 2: 96 sectors (48KB)  → 0x20000

; ---- Entry Point ----
boot_start:
    cli
    ; Setup segments
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7C00                  ; Stack below bootloader, grows down
    sti

    ; Save boot drive number (BIOS passes it in DL)
    mov [boot_drive], dl

    ; ---- Print Boot Splash ----
    mov si, msg_splash
    call print_string_16

    ; ---- Load Kernel from Disk (LBA — works on USB/HDD/floppy) ----
    mov si, msg_loading
    call print_string_16

    ; Pass 1: LBA 1, 128 sectors → 0x10000
    mov word  [dap+2], KERNEL_SECTORS_1
    mov word  [dap+4], KERNEL_LOAD_OFF
    mov word  [dap+6], KERNEL_LOAD_SEG
    mov dword [dap+8], 1
    mov ah, 0x42
    mov dl, [boot_drive]
    mov si, dap
    int 0x13
    jc .disk_error

    ; Pass 2: LBA 129, 96 sectors → 0x20000
    mov word  [dap+2], KERNEL_SECTORS_2
    mov word  [dap+6], KERNEL_LOAD_SEG2
    mov dword [dap+8], 129
    mov ah, 0x42
    mov dl, [boot_drive]
    mov si, dap
    int 0x13
    jc .disk_error

    mov si, msg_ok
    call print_string_16

    ; ---- Enable A20 Line ----
    mov si, msg_a20
    call print_string_16
    call enable_a20
    mov si, msg_ok
    call print_string_16

    ; ---- Detect Memory Map (BIOS E820) ----
    xor ax, ax
    mov es, ax                      ; ES = 0 for di addressing
    mov di, 0x0500                  ; Store entries at physical 0x0500
    xor ebx, ebx                    ; Continuation = 0 (start)
    xor bp, bp                      ; Entry count

.e820_loop:
    mov eax, 0xE820
    mov ecx, 24
    mov edx, 0x534D4150             ; 'SMAP'
    int 0x15
    jc .e820_done
    cmp eax, 0x534D4150
    jne .e820_done
    inc bp
    add di, 24
    test ebx, ebx
    jnz .e820_loop

.e820_done:
    mov word [0x04FC], bp

    ; ---- Switch to Protected Mode ----
    mov si, msg_pmode
    call print_string_16

    cli                             ; Disable interrupts for mode switch
    lgdt [gdt_descriptor]           ; Load GDT

    ; Set PE (Protection Enable) bit in CR0
    mov eax, cr0
    or eax, 1
    mov cr0, eax

    ; Far jump to 32-bit code (flushes prefetch queue)
    jmp GDT_CODE_SEG:protected_mode_entry

; ---- Disk Error Handler ----
.disk_error:
    mov si, msg_disk_err
    call print_string_16
    mov si, msg_halt
    call print_string_16
    cli
    hlt

; ============================================================================
; 16-bit Helper Routines
; ============================================================================

; Print null-terminated string (SI = pointer)
print_string_16:
    pusha
.loop:
    lodsb
    or al, al
    jz .done
    mov ah, 0x0E                    ; BIOS teletype
    mov bh, 0x00
    int 0x10
    jmp .loop
.done:
    popa
    ret

; Enable A20 via Fast A20 Gate (Port 0x92)
; Falls back to keyboard controller method if needed
enable_a20:
    ; Try Fast A20
    in al, 0x92
    test al, 2
    jnz .a20_done                   ; Already enabled
    or al, 2
    and al, 0xFE                    ; Don't trigger reset
    out 0x92, al

    ; Verify A20
    call check_a20
    jnz .a20_done

    ; Fallback: Keyboard Controller method
    call .a20_keyboard
.a20_done:
    ret

.a20_keyboard:
    cli
    call .a20_wait_input
    mov al, 0xAD                    ; Disable keyboard
    out 0x64, al
    call .a20_wait_input
    mov al, 0xD0                    ; Read output port
    out 0x64, al
    call .a20_wait_output
    in al, 0x60
    push eax
    call .a20_wait_input
    mov al, 0xD1                    ; Write output port
    out 0x64, al
    call .a20_wait_input
    pop eax
    or al, 2                        ; Set A20 bit
    out 0x60, al
    call .a20_wait_input
    mov al, 0xAE                    ; Enable keyboard
    out 0x64, al
    call .a20_wait_input
    sti
    ret

.a20_wait_input:
    in al, 0x64
    test al, 2
    jnz .a20_wait_input
    ret

.a20_wait_output:
    in al, 0x64
    test al, 1
    jz .a20_wait_output
    ret

; Check if A20 is enabled (ZF=0 if enabled)
check_a20:
    pushf
    push ds
    push es
    push di
    push si
    xor ax, ax
    mov es, ax
    mov di, 0x0500
    not ax
    mov ds, ax
    mov si, 0x0510
    mov al, byte [es:di]
    push ax
    mov al, byte [ds:si]
    push ax
    mov byte [es:di], 0x00
    mov byte [ds:si], 0xFF
    cmp byte [es:di], 0xFF
    pop ax
    mov byte [ds:si], al
    pop ax
    mov byte [es:di], al
    pop si
    pop di
    pop es
    pop ds
    popf
    ret

; ============================================================================
; GDT (Global Descriptor Table)
; ============================================================================
gdt_start:
gdt_null:
    dq 0x0000000000000000           ; Null descriptor (required)

gdt_code:                           ; Code segment: 0x00000000 - 0xFFFFFFFF
    dw 0xFFFF                       ; Limit (low)
    dw 0x0000                       ; Base (low)
    db 0x00                         ; Base (middle)
    db 0b10011010                   ; Access: Present, Ring 0, Code, Exec/Read
    db 0b11001111                   ; Flags: 4KB granularity, 32-bit + Limit (high)
    db 0x00                         ; Base (high)

gdt_data:                           ; Data segment: 0x00000000 - 0xFFFFFFFF
    dw 0xFFFF
    dw 0x0000
    db 0x00
    db 0b10010010                   ; Access: Present, Ring 0, Data, Read/Write
    db 0b11001111
    db 0x00

gdt_end:

gdt_descriptor:
    dw gdt_end - gdt_start - 1     ; GDT size
    dd gdt_start                    ; GDT address

GDT_CODE_SEG equ gdt_code - gdt_start
GDT_DATA_SEG equ gdt_data - gdt_start

; ============================================================================
; Data Section
; ============================================================================
boot_drive:     db 0

; Disk Address Packet for INT 13h LBA read (AH=42h)
dap:
    db 0x10, 0      ; packet size (16), reserved
    dw 0            ; sector count   (set at runtime)
    dw 0            ; buffer offset  (set at runtime)
    dw 0            ; buffer segment (set at runtime)
    dd 0            ; LBA low        (set at runtime)
    dd 0            ; LBA high       (always 0 for us)

msg_splash:     db 13, 10, " AMoonOS v0.1", 13, 10, 0
msg_loading:    db " Load..", 0
msg_a20:        db " A20..", 0
msg_pmode:      db " PM..", 13, 10, 0
msg_ok:         db "OK ", 0
msg_disk_err:   db "DISK ERR", 13, 10, 0
msg_halt:       db "HALT", 0

; ============================================================================
; 32-bit Protected Mode Entry
; ============================================================================
[BITS 32]
protected_mode_entry:
    ; Setup segment registers for 32-bit mode
    mov ax, GDT_DATA_SEG
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax
    mov esp, 0x90000                ; Stack at ~576KB

    ; Jump to Rust kernel loaded at 0x10000
    jmp 0x10000

; ============================================================================
; Boot Sector Padding & Signature
; ============================================================================
times 510 - ($ - $$) db 0
dw 0xAA55                          ; Magic boot signature
