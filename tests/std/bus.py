"""The I2C of `hal` against a memory made here (24C02: 256 bytes, address 0x50), wire by wire. The wires
are the functions that a chip has in the HAL; the state of the two sides lives at a fixed address."""
import pathlib, re

HAL = pathlib.Path(__file__).resolve().parents[2] / "carla-std" / "hal.crl"


def main():
    text = HAL.read_text()
    i2c = text[text.index("using i2c ="):]
    code = """const io := @import("stdio");
-- 0 SDA of the master, 1 SCL, 2 SDA of the memory, 3 state, 4 bits, 5 the byte, 6 the place, 7 bad moves, 8 stretches left
int* st = fn(int i) { .(0x30000000 as int*) + i }
byte* cell = fn(int i) { .(0x30001000 as byte*) + i }
int line = fn() { st(0).* & st(2).* }
void delay_us = fn(int us) {}
void sda = fn(int v) {
    let before := line(); st(0).* = v; let now := line();
    if st(1).* == 1 && before != now {
        if now == 0 { st(3).* = 1; st(4).* = 0; st(5).* = 0; st(2).* = 1; }       -- start: the address comes
        else { st(3).* = 0; st(2).* = 1; }                                       -- stop
    }
}
void scl = fn(int v) {
    if st(1).* == v { return; }
    st(1).* = v;
    let state := st(3).*;
    if state == 0 { return; }
    if v == 1 {
        if st(4).* < 8 && state != 4 { st(5).* = st(5).* * 2 + line(); }
        if st(4).* == 8 && state == 4 && line() == 1 { st(3).* = 5; }              -- no more
        st(4).* = st(4).* + 1;
        return;
    }
    let bits := st(4).*;
    if bits == 8 && state != 4 {
        let got := st(5).*;
        let ok := 1;
        if state == 1 { if got / 2 != 0x50 { ok = 0; st(3).* = 0; } else { if got % 2 == 1 { st(3).* = 6; } else { st(3).* = 2; } } }
        if state == 2 { st(6).* = got; st(3).* = 3; }
        if state == 3 { let c := cell(st(6).*); c.* = got as byte; st(6).* = .(st(6).* + 1) % 256; }
        st(2).* = 1 - ok;
        if ok == 0 { st(2).* = 1; }
        return;
    }
    if bits == 9 || state == 4 || state == 6 {
        if bits == 9 { st(4).* = 0; st(5).* = 0; st(2).* = 1; if state == 6 { st(3).* = 4; } }
        if st(3).* == 4 {
            if st(4).* == 8 { st(2).* = 1; st(6).* = .(st(6).* + 1) % 256; }
            else { let c := cell(st(6).*); st(2).* = .(c.* as uint8 as int) >> .(7 - st(4).*) & 1; }
        }
    }
}
bool hal_twi_start = fn(int sda, int scl, int khz) { false }
void hal_twi_begin = fn() {}
void hal_twi_end = fn() {}
bool hal_twi_out = fn(uint8 v) { false }
uint8 hal_twi_in = fn(bool more) { 0 as uint8 }
void wire_start = fn(int pin) {}
void wire_low = fn(int pin) { if pin == 1 { sda(0); } else { scl(0); } }
void wire_high = fn(int pin) { if pin == 1 { sda(1); } else { scl(1); } }
bool pin_read = fn(int pin) { if pin == 1 { return line() == 1; } if st(8).* > 0 { st(8).* = st(8).* - 1; return false; } st(1).* == 1 }

""" + i2c + """
@_start
int main = fn() {
    constexpr(runa: os ~= Linux) { return 0; }
    constexpr(runa: arch == x86_64) { let _m := syscall! 0x9(0x30000000, 8192, 3, 0x32, -1, 0); }
    @for i in (0, 1, 2) { st($i).* = 1; }
    let bus := i2c.init(1, 2, 100);
    io.printf("% % ", bus.found(0x50 as uint8), bus.found(0x51 as uint8));
    let from := .[uint8; 6] { 250 as uint8, 1 as uint8, 128 as uint8, 255 as uint8, 0 as uint8, 165 as uint8 };
    io.printf("% ", bus.write(0x50 as uint8, &from as byte*, 6));
    let to := .[uint8; 6] { 9 as uint8, 9 as uint8, 9 as uint8, 9 as uint8, 9 as uint8, 9 as uint8 };
    let at := 250 as uint8;
    let _w := bus.write(0x50 as uint8, &at as byte*, 1);
    io.printf("%:", bus.read(0x50 as uint8, &to as byte*, 5));
    let i := 0;
    while i < 6 { io.printf(" %", to[i]); i++; }
    st(8).* = 7;                                        -- the memory holds the clock down for a while
    let set := bus.set(0x50 as uint8, 10 as uint8, 77 as uint8);
    if let v, ok := bus.get(0x50 as uint8, 10 as uint8); true { io.printf("\\n% % % ", set, v, ok); }
    if let v, ok := bus.get(0x33 as uint8, 10 as uint8); true { io.printf("%", ok); }
    io.printf(" lines % %\\n", line(), st(1).*);
    0
}
"""
    return code, "1 0 1 1: 1 128 255 0 165 9\n1 77 1 0 lines 1 1\n"
