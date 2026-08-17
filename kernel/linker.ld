/* ============================================================================
 * AMoonOS Kernel Linker Script
 * Bootloader jumps to 0x10000 -> trampoline (32-bit) -> 64-bit Rust _start
 * ============================================================================ */

ENTRY(_start)

SECTIONS
{
    . = 0x10000;

    /* Trampoline MUST be first: 32-bit PM -> 64-bit Long Mode transition */
    .text._long_mode_entry ALIGN(16) :
    {
        KEEP(*(.text._long_mode_entry))
    }

    .text ALIGN(16) :
    {
        *(.text._start)
        *(.text .text.*)
    }

    .rodata ALIGN(8) :
    {
        *(.rodata .rodata.*)
    }

    .data ALIGN(8) :
    {
        *(.data .data.*)
    }

    .bss ALIGN(8) :
    {
        __bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        __bss_end = .;
    }

    __kernel_end = .;

    /DISCARD/ :
    {
        *(.eh_frame)
        *(.comment)
        *(.note.*)
    }
}
