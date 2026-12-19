/* sdk/cmf-wp2-app/app.ld with a bigger image: figOS's code and fonts (the loader's 128 KiB app limit does not fit
   them; stage 3 gives the figOS image its own limit). */
MEMORY
{
  APP (rwx) : ORIGIN = 0, LENGTH = 0x400000
}

ENTRY(_start)

SECTIONS
{
  .wp2info : { KEEP(*(.wp2info)) KEEP(*(.wp2info.features)) } > APP
  .entry : { KEEP(*(.entry)) } > APP
  .text : { *(.text .text.*) } > APP
  .rodata : { *(.rodata .rodata.*) } > APP
  .data : { *(.data .data.*) *(.bss .bss.* COMMON) } > APP
  /DISCARD/ : { *(.ARM.exidx .ARM.exidx.* .ARM.extab.*) }
}
