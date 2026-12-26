# Pico board for the VSA Simulator: REPL on UART0 instead of USB.
set(PICO_BOARD "pico")
set(PICO_PLATFORM "rp2040")
# Use the compiler's own routines instead of the boot ROM ones, so the
# simulator only needs a very small boot ROM.
set(PICO_DEFAULT_DOUBLE_IMPL pico_double_compiler)
set(PICO_DEFAULT_DIVIDER_IMPL pico_divider_compiler)
set(PICO_DEFAULT_BIT_OPS_IMPL pico_bit_ops_compiler)
set(PICO_DEFAULT_MEM_OPS_IMPL pico_mem_ops_compiler)
set(PICO_DEFAULT_PRINTF_IMPL pico_printf_compiler)
add_compile_definitions(VSA_SIM_NO_ROM_FLOAT=1)
