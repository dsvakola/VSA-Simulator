# Pico firmware

`pico-micropython.bin` is MicroPython v1.24.1 for the RP2040, built from the
official MicroPython source (https://github.com/micropython/micropython,
tag v1.24.1) for the simulated Raspberry Pi Pico W in VSA Simulator.

How it was built:

1. Copy the `VSA_PICO` folder into `ports/rp2/boards/` of the MicroPython source.
2. Apply `rp2-port-changes.diff` (it leaves out the boot ROM's floating-point
   routines, so the firmware does its own maths).
3. In `ports/rp2`, run `make submodules` and then
   `MICROPY_GIT_TAG=v1.24.1 make BOARD=VSA_PICO`.
4. Copy `build-VSA_PICO/firmware.bin` here as `pico-micropython.bin`.

The board differs from a standard Pico: the REPL is on UART0 (no USB), the
on-board LED is GP25, and the maths, divider and memory routines are compiled
in rather than taken from the boot ROM.

MicroPython is under the MIT licence; the Raspberry Pi Pico SDK is under the
BSD 3-Clause licence. See THIRD-PARTY-NOTICES.txt in the project folder.

# ESP8266 firmware (tests only)

`esp8266-micropython.bin` (ESP8266_GENERIC v1.24.1 from micropython.org) is
no longer built into VSA Simulator: Espressif's SDK inside it may be used on
ESP8266 chips only. The program asks the user to download it and add it once
(File > ESP8266 MicroPython firmware). The copy here is read only by
`cargo test`; do not publish it with the source code. Tests that need it
fail with a clear message when it is missing.