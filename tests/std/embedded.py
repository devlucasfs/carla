"""`embedded` without a board: two HALs made here (one of wires, against the 24C02 memory of bus.py, and one
that is a bus by itself), and the parts that need no chip."""
import pathlib

BUS = (pathlib.Path(__file__).resolve().parent / "bus.py").read_text()
MEMORY = BUS[BUS.index("-- 0 SDA of the master"):BUS.index("bool hal_twi_start")]
# the state of the memory goes in each call, so any system can run it
MEMORY = MEMORY[MEMORY.index("int line"):].replace("void delay_us = fn(int us) {}\n", "")
for one in ("line", "sda", "scl"):
    MEMORY = MEMORY.replace(f"{one}()", f"{one}(m)").replace(f"{one} = fn(int v)", f"{one} = fn(int* m, int v)")
MEMORY = MEMORY.replace("line = fn(m)", "line = fn(int* m)").replace("int line = fn()", "int line = fn(int* m)")
MEMORY = MEMORY.replace("st(", "at(m, ").replace("cell(", "cell(m, ")
MEMORY = "int* at = fn(int* m, int i) { m + i }\nbyte* cell = fn(int* m, int i) { .(m + 32) as byte* + i }\n" + MEMORY


def main():
    return """const io := @import("stdio");
..@import("embedded");
..@import("text");
..@import("memory");
""" + MEMORY + """
-- One HAL: the wires. The second pin holds the clock down for a while when 8 says so.
using data_wire = |int*|;
extend data_wire { void high = fn(self) { sda(self->0.*, 1); } void low = fn(self) { sda(self->0.*, 0); } bool read = fn(self) { line(self->0.*) == 1 } }
using clock_wire = |int*|;
extend clock_wire {
    void high = fn(self) { scl(self->0.*, 1); }
    void low  = fn(self) { scl(self->0.*, 0); }
    bool read = fn(self) { let m := self->0.*; if m[8] > 0 { m[8] = m[8] - 1; return false; } return m[1] == 1; }
}
using fake_clock = |uint32|;
extend fake_clock { uint32 micros = fn(self) { self->0.* } void delay_us = fn(self, int us) { self->0.* += us as uint32; } }

-- A bus of the user, over the wires: with the two methods it's an I2cBus
using soft_bus = |data_wire*, clock_wire*, fake_clock*|;
extend soft_bus {
    bool write = fn(self, uint8 address, byte* data, int count) { wire_write(self->0.*, self->1.*, self->2.*, 5, address, data, count) }
    bool read  = fn(self, uint8 address, byte* data, int count) { wire_read(self->0.*, self->1.*, self->2.*, 5, address, data, count) }
}
-- Another HAL: no wires at all, a device that gives back its register + 1
using other_bus = |int|;
extend other_bus {
    bool write = fn(self, uint8 address, byte* data, int count) { if count > 0 { self->0.* = data[0] as int; } address == 9 }
    bool read  = fn(self, uint8 address, byte* data, int count) { data[0] = .(self->0.* + 1) as byte; address == 9 }
}
using port = |int, c_strz|;                      -- a serial that writes on the screen and reads a text
extend port {
    void put = fn(self, uint8 v) { let one := .[byte; 1] { v as byte }; if v != 13 { io.printf("%", .(&one as byte*)[0] as uint8); io.printf(" "); } self->0.* += 1; }
    bool ready = fn(self) { true }
    uint8 get = fn(self) { let s := self->1.*; let c := s[0]; self->1.* = .(s as byte* + 1) as c_strz; c as uint8 }
}
-- A loop of pins for the SPI: what goes out comes back inverted
using loop_pin = |int*|;
extend loop_pin { void high = fn(self) { let m := self->0.*; m[20] = 1; } void low = fn(self) { let m := self->0.*; m[20] = 0; } bool read = fn(self) { let m := self->0.*; m[20] == 0 } }
using no_pin = |int|;
extend no_pin { void high = fn(self) {} void low = fn(self) {} }

data_wire a_data = fn(int* m) { return m,; }
clock_wire a_clock = fn(int* m) { return m,; }
fake_clock a_time = fn() { return 0 as uint32,; }
soft_bus a_soft = fn(data_wire* d, clock_wire* k, fake_clock* c) { return d, k, c; }
other_bus an_other = fn() { return 0,; }
port a_port = fn(c_strz s) { return 0, s; }
loop_pin a_loop = fn(int* m) { return m,; }
no_pin a_none = fn() { return 0,; }

void device = fn<B: I2cBus>(B* bus, uint8 address) {
    let set := i2c_set(bus, address, 10 as uint8, 77 as uint8);
    if let v, ok := i2c_get(bus, address, 10 as uint8); true {
        io.printf("% % % % %\\n", i2c_found(bus, address), i2c_found(bus, address + 1), set, v, ok);
    }
}

@_start
int main = fn() {
    let m := alloc(4096 as ulong) as int*;
    @for i in (0, 1, 2) { m[$i] = 1; }
    let d := a_data(m); let k := a_clock(m); let time := a_time();
    let soft := a_soft(&d, &k, &time); let other := an_other();
    m[8] = 7;
    device(&soft, 0x50 as uint8);
    device(&other, 9 as uint8);

    let from := .[uint8; 6] { 250 as uint8, 1 as uint8, 128 as uint8, 255 as uint8, 0 as uint8, 165 as uint8 };
    let to := .[uint8; 6] { 9 as uint8, 9 as uint8, 9 as uint8, 9 as uint8, 9 as uint8, 9 as uint8 };
    let w := soft.write(0x50 as uint8, &from as byte*, 6); let at := 250 as uint8; let _w := soft.write(0x50 as uint8, &at as byte*, 1);
    let r := soft.read(0x50 as uint8, &to as byte*, 5);
    io.printf("% %: % % % % % % lines % %\\n", w, r, to[0], to[1], to[2], to[3], to[4], to[5], line(m), m[1]);
    let was := time.micros(); wait_ms(&time, 3 as uint32); io.printf("%\\n", time.micros() - was);

    let sck := a_none(); let pin := a_loop(m);
    io.printf("% %\\n", pin_swap(&sck, &pin, &pin, 165 as uint8), pin_swap(&sck, &pin, &pin, 0 as uint8));

    let p := a_port("oi\\r\\nabc\\n");
    say(&p, -120); say(&p, 4000000000 as uint32); say(&p, true); say(&p, 0); say_line(&p, "z"::view());
    let sent := &p; io.printf("| %\\n", sent->0.*);
    let text := .[byte; 4] { 0 as byte, 0 as byte, 0 as byte, 0 as byte };
    let one := hear_line(&p, &text as byte*, 4); let first := text[1]; let two := hear_line(&p, &text as byte*, 2);
    io.printf("% % % %\\n", one, first, two, text[1]);

    let button := debounce.init(); let count := 0; let t := 0;
    -- down at 30 ms with bounces for 10, up at 100, down again at 200
    while t < 300 { let down := .(t >= 30 && t < 100 && .(t > 40 || t % 3 != 1)) || t >= 200; if button.update(down, .(t * 1000) as uint32) { count++; } t++; }
    let tick := every.init(10000 as uint32); let ticks := 0; t = 0;
    while t < 105 { if tick.due(.(t * 1000) as uint32) { ticks++; } t++; }
    io.printf("% %\\n", count, ticks);
    0
}
""", """1 0 1 77 1
1 0 1 11 1
1 1: 1 128 255 0 165 9 lines 1 1
3000
90 255
45 49 50 48 52 48 48 48 48 48 48 48 48 48 116 114 117 101 48 122 10 | 22
2 105 2 98
2 10
"""
