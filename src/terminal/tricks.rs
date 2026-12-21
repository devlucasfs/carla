pub const TRICK_MSG: &str =
    "Tricks are a simple feature of the Carla Compiler. \
    They are flags that are not associated with any specific command. \
    We call them tricks because they usually modify the compiler's \
    behavior globally, giving users greater control over their \
    project workflow.";

pub const TRICKS: &[(&str, &str, &str)] = &[
    (
        "--platform:<ns>",
        "Flags such as --main use @target fields with their own names \
        as default values. The --platform trick changes the @target \
        field to @<ns>, where <ns> represents the selected platform \
        namespace. This allows you to define default values for flags \
        across different platforms.",
        "carla upload --platform:esp32",
    ),
    (
        "--larch:<arch>-<os>",
        "Chooses the machine that the `llvm` target compiles to: \
        x86_64-linux, aarch64-linux, riscv64-linux, x86_64-windows or \
        aarch64-windows (the os may be left out: the one of this \
        machine); a bare-metal core, the same for every vendor: \
        armv6m, armv7m, armv7em, armv8m.base or armv8m.main, with \
        +fp (single precision FPU), +fpdp (double too) or +dsp \
        (armv8m.main), or riscv32 and its letters (riscv32imc, \
        riscv32imafc), which makes a static-archive to link with \
        your chip's startup; or a chip, a core with its board \
        (memories, boot, UART), which makes a firmware: stm32f103, \
        stm32f205, stm32f405 or esp32c3. int is 32-bit on cores \
        and chips. Without it, `llvm` compiles to this machine. By \
        default no libc is linked: see --libc.",
        "carla build -t llvm --larch:stm32f405",
    ),
    (
        "--libc",
        "Links the `llvm` target for a Linux larch with the glibc of \
        that machine, when Samar finds one (and says so). Without it, \
        Carla links no libc: a static binary that starts at Carla's \
        own entry and makes its own syscalls.",
        "carla build -t llvm --larch:x86_64-linux --libc",
    ),
];
