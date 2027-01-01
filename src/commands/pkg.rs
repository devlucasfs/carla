use colorize::AnsiColor;

#[allow(unused_imports)]
use crate::{command, command_fn, terminal::Command, versions::FIRST_VERSION_EVER};
use crate::{
    package_manager, utils::compiler_outputs::CompilerOutputs,
};

command_fn!(pkg(args) {
    install:  String = "install",
    update:   String = "update",
    provider: String = "provider" || "github".into(),
    @bool global     = "global",
    @bool help       = "help",
    @bool no_setup   = "no-setup",
} => {

    if help {
        println!(
            "
    {title} {desc}

    {usage}
        carla pkg {install} <package> [{provider} <provider>] [{global}]
        carla pkg {update}  <package> [{provider} <provider>] [{global}]

    {flags}
        {i}, {install} <package>     Package you want to install
        {u}, {update}  <package>     Package you want to update
        {p}, {provider} <provider>   Package provider {default}
        {g}, {global}                Install in the libs path {recommended}
        {n}, {no_setup}              Only install it, and don't change your project
        {h}, {help}                  Show this message

    {examples}
        {c1}
        carla pkg --install author@lib --global

        {c2}
        carla pkg -i author@lib -g

        {c3}
        carla pkg --update author@lib --global

    {notes}
        {dot} Use {install} or {update}, never both in the same command.
        {dot} In a project, {install} also puts the library in its {eva} and the {crl} in
          its main file. What you wrote in them stays as it is.
        {dot} If no provider is given, {github} is used.
        {dot} A repository with a {binaries} folder isn't compiled: the file of your target,
          {pattern}, goes to the libs path.
        {dot} So do {parts}, the libraries that it opens later, and
          {web}, that is the one of the web.
        {dot} Its {header} becomes {named} in the libs path.
    ",
            title = "carla pkg".cyan().bold(),
            desc = "- manage your packages into your Carla project".grey(),
            usage = "USAGE".yellow().bold(),
            flags = "FLAGS".yellow().bold(),
            examples = "EXAMPLES".yellow().bold(),
            notes = "NOTES".yellow().bold(),
            install = "--install".green(),
            update = "--update".green(),
            provider = "--provider".green(),
            global = "--global".green(),
            help = "--help".green(),
            i = "-i".green(),
            u = "-u".green(),
            p = "-p".green(),
            g = "-g".green(),
            h = "-h".green(),
            n = "-n".green(),
            no_setup = "--no-setup".green(),
            default = "(default: github)".grey(),
            recommended = "(recommended)".grey(),
            c1 = "# Install a package from GitHub into the libs path".grey(),
            c2 = "# Same thing, using the short flags".grey(),
            c3 = "# Update an installed package".grey(),
            dot = "•".cyan(),
            github = "github".bold(),
            eva = "target.eva".bold(),
            crl = ".h.crl".bold(),
            binaries = "lib-binaries".bold(),
            pattern = "lib<repository>-<target>.<so|dll|dylib>".bold(),
            parts = "lib<repository>-<part>-<target>".bold(),
            web = "<repository>-web.js".bold(),
            header = "include.h.crl".bold(),
            named = "<repository>.h.crl".bold(),
        );

        return;
    }

    match (install, provider, global, update) {
        (Some(pkg), p, g, None)      => package_manager::install::service(pkg, p, g, !no_setup),
        (None,      p, g, Some(pkg)) => package_manager::update::service(pkg, p, g),

        _ => CompilerOutputs::fatal("That isn't a valid command pattern. Try to use `carla pkg --help` to listen all possible commands and their examples"),
    }
});

pub const PKG: Command = command! {
    name: "pkg",
    description: "Manage your packages into your Carla project",
    since: FIRST_VERSION_EVER,
    example: "",
    flags: {
        Evaluated("provider", "p") => "Package provider. Eg. Github",
        Evaluated("install", "i") => "Package you want to install",
        Evaluated("update", "u") => "Package you want to update",

        Boolean("global", "g") => "Use it to install the package in the libs path (recommended)",
        Boolean("no-setup", "n") => "Only install it: target.eva and your main file stay as they are",
        Boolean("help", "h") => "See all pkg flags and how to use them",
    },
    function: pkg,
};
