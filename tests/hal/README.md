# Tests of `hal`

They run on a board and write to its serial at 115200 baud. No wires are needed.

| Program | Where | What it looks at |
|---|---|---|
| `blink.crl` | any of the three | the LED, to be seen |
| `common.crl` | any of the three | serial, pins, `micros`, `millis`, `delay_*`, `ticker` |
| `uno.crl` | Arduino Uno | PWM read back in the pin, pull-up, analog, SPI, a line of the serial |
| `esp32.crl` | ESP32 | the same, with the SPI connected to itself inside of the chip |
| `stm32.crl` | STM32F103 | the same, for `claude-guide/tests/mcu/blue_pill.py` (an emulator) |
| `esp32_names.crl` | ESP32, ESP32-C3 | functions named as others of the ROM and of the IDF (`write`, `strcmp`, `uart_flush`...) |
| `own_hal.crl` | Uno, ESP32 | two HALs in the same chip, `hal` and one made in the file, under the same drivers of `embedded` |
| `esp32_buses.crl` | ESP32, ESP32-S3, ESP32-C3 | SPI with and without DMA, connected to itself inside of the chip, and the I2C of the chip with nobody in it |
| `esp32_analog.crl` | the same | the analog, and a pin that has none |
| `esp32_pwm.crl` | the same | the channels: a pin takes a free one, and gives it back. It ends with an error, on purpose |
| `esp32_wifi.crl` | the same | the radio, `scan`, `share`, and a network that doesn't exist |
| `threads.crl` | ESP32 | everything of `threads` in the two cores, and that no memory is lost |
| `atomics.crl` | any of the three | every `atomic!`, in 32 bits |
| `atomics_hardware.crl` | Arduino Uno | `atomic!` against an interrupt, and in registers that the hardware changes: where it holds and where it does not |
| `atomics_uno.crl` | Arduino Uno | a bit of a port changed with one instruction |
| `concepts.crl` | any of the three | functions with concepts, with values of 1 to 8 bytes, a float and a tuple |
| `panics.crl` | any of the three | `volatile!`, `nopanic!`, and a `panic!` that says so in the serial |
| `i2c_speed.crl` | Uno, ESP32 | how long an address takes at 100 and 400 kHz |

The protocol of the I2C and the rest of `embedded` are tested without a board, in `tests/std/bus.py` and
`tests/std/embedded.py`.
