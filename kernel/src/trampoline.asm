; ============================================================================
; AMoonOS - Long Mode Trampoline (32-bit Protected Mode → 64-bit Long Mode)
; ============================================================================
; Bootloader jumps to 0x10000 in 32-bit protected mode.
; This stub builds PAE page tables, enables Long Mode, then calls _start.
;
; Page table layout (PAE, 2MB pages, identity maps 0–1GB):
;   PML4  @ 0x70000  (1 active entry: PML4[0] → PDPT)
;   PDPT  @ 0x71000  (1 active entry: PDPT[0] → PD)
;   PD    @ 0x72000  (512 entries, 2MB each → covers 0x00000000–0x3FFFFFFF)
; ============================================================================

[BITS 32]

extern _start

section .text._long_mode_entry

global long_mode_entry
long_mode_entry:
    cli

    ; ---- 1. Zero out page table region: 0x70000–0x72FFF (3 × 4KB) ----
    mov  edi, 0x70000
    xor  eax, eax
    mov  ecx, (3 * 4096) / 4        ; 3072 dwords
    rep  stosd

    ; ---- 2. PML4[0] → PDPT @ 0x71000  (Present | Writable) ----
    mov  dword [0x70000], 0x71003
    mov  dword [0x70004], 0

    ; ---- 3. PDPT[0] → PD @ 0x72000  (Present | Writable) ----
    mov  dword [0x71000], 0x72003
    mov  dword [0x71004], 0

    ; ---- 4. Fill PD: 512 × 2MB identity-map entries ----
    ; Entry = phys_addr | 0x83  (PS=1 2MB page, RW=1, P=1)
    ; 512 × 2MB = 1GB  →  covers 0x00000000–0x3FFFFFFF
    ; add 0x200000 each iteration — never touches flag bits 0-7
    mov  edi, 0x72000
    mov  eax, 0x83
    mov  ecx, 512
.pd_fill:
    mov  dword [edi],   eax
    mov  dword [edi+4], 0
    add  eax, 0x200000
    add  edi, 8
    loop .pd_fill

    ; ---- 5. Load 64-bit GDT ----
    lgdt [gdt64_ptr]

    ; ---- 6. Enable PAE in CR4 (bit 5) ----
    mov  eax, cr4
    or   eax, (1 << 5)
    mov  cr4, eax

    ; ---- 7. Load PML4 address into CR3 ----
    mov  eax, 0x70000
    mov  cr3, eax

    ; ---- 8. Enable EFER.LME (MSR 0xC0000080, bit 8) ----
    mov  ecx, 0xC0000080
    rdmsr
    or   eax, (1 << 8)
    wrmsr

    ; ---- 9. Enable paging CR0.PG (bit 31) → activates Long Mode ----
    mov  eax, cr0
    or   eax, (1 << 31)
    mov  cr0, eax

    ; ---- 10. Far jump → loads CS = 0x08 (code64), enters 64-bit mode ----
    push dword 0x08
    mov  eax, long_mode_64
    push eax
    retf                            ; pops EIP = eax, CS = 0x08

; ============================================================================
; Embedded GDT64
; ============================================================================
align 8
gdt64:
    dq  0x0000000000000000          ; 0x00: null descriptor

    ; 0x08: 64-bit code — access=0x9A (P|DPL0|S|exec+read), flags=0xA0 (G=1 L=1 D=0)
    dw  0x0000, 0x0000
    db  0x00, 0x9A, 0xA0, 0x00

    ; 0x10: data/stack — access=0x92 (P|DPL0|S|read+write), flags=0xCF (G=1 B=1)
    dw  0xFFFF, 0x0000
    db  0x00, 0x92, 0xCF, 0x00
gdt64_end:

gdt64_ptr:
    dw  gdt64_end - gdt64 - 1      ; limit
    dd  gdt64                       ; 32-bit base (kernel is in low 4GB)

; ============================================================================
; 64-bit entry — jumped to from far jump above
; ============================================================================
[BITS 64]
long_mode_64:
    mov  ax, 0x10
    mov  ds, ax
    mov  es, ax
    mov  fs, ax
    mov  gs, ax
    mov  ss, ax
    mov  rsp, 0x90000
    xor  rbp, rbp
    call _start
.halt:
    cli
    hlt
    jmp  .halt
