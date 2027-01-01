use std::{
    path::{Path, PathBuf},
    process::Command,
    env,
    fs
};

use colorize::AnsiColor;

use crate::{
    commands::build::Build,
    package_manager::{Provider, setup},
    utils::{compiler_outputs::CompilerOutputs, sys},
};

const ARTIFACT_EXTENSIONS: &[&str] = &[
    "so",
    "a",
    "dll",
    "lib",
    "mylib",
];

/// A library that is already compiled has this folder, with one file for each target:
/// `lib<repository>-<target>.<so|dll|dylib>`, as `libfoo-x86_64-linux.so`.
const BINARIES: &str = "lib-binaries";
const HEADER: &str = "include.h.crl";
/// Where the header may be, in this order.
const HEADER_FOLDERS: [&str; 3] = ["", BINARIES, "src"];

fn shared_extension(os: &str) -> &'static str {
    match os {
        "windows" => "dll",
        "darwin" => "dylib",
        _ => "so",
    }
}

/// The name that `shared:<package>` finds when it links.
fn library_name(package: &str, extension: &str) -> String {
    let prefix = if package.to_lowercase().starts_with("lib") { "" } else { "lib" };
    format!("{prefix}{package}.{extension}")
}

/// Whole or not at all: a program may be using the old one.
fn place(from: &Path, folder: &Path, name: &str) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    let temporary = folder.join(format!(".{name}.new"));
    fs::copy(from, &temporary)
        .and_then(|_| fs::rename(&temporary, folder.join(name)))
        .inspect_err(|_| _ = fs::remove_file(&temporary))
}

/// The file of this machine, and the ones of the same architecture for the other systems, that a
/// cross build links to. Only one for each extension, as they lose the target in the name.
fn binaries_for(folder: &Path, package: &str, arch: &str, os: &str) -> Vec<(PathBuf, &'static str)> {
    let mut found: Vec<(PathBuf, &'static str)> = Vec::new();
    for os in [os, "linux", "windows", "darwin", "android"] {
        let extension = shared_extension(os);
        let path = folder.join(format!("lib{package}-{arch}-{os}.{extension}"));
        if path.is_file() && found.iter().all(|(_, known)| *known != extension) {
            found.push((path, extension));
        }
    }
    found
}

/// The other libraries that this one opens when it needs them: `lib<package>-<part>-<arch>-<os>.so`, as
/// `libfoo-video-x86_64-linux.so`, that is installed as `libfoo-video.so`. Only the ones of this machine.
fn parts_for(folder: &Path, package: &str, arch: &str, os: &str) -> Vec<(PathBuf, String)> {
    let extension = shared_extension(os);
    let (start, end) = (format!("lib{package}-"), format!("-{arch}-{os}.{extension}"));
    let mut found: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let part = name.strip_prefix(&start)?.strip_suffix(&end)?;
            (!part.is_empty()).then(|| (entry.path(), library_name(&format!("{package}-{part}"), extension)))
        })
        .collect();
    found.sort();
    found
}

/// For `carla build -t wasm64-web` a library is a file of JavaScript: `<package>-web.js`, that is installed as `<package>.js`.
fn web_for(folder: &Path, package: &str) -> Option<(PathBuf, String)> {
    let path = folder.join(format!("{package}-web.js"));
    path.is_file().then(|| (path, format!("{package}.js")))
}

/// Without compiling anything. Gives how many files were copied.
fn install_binaries(source: &Path, destination: &Path, package: &str) -> Result<usize, String> {
    let (arch, os) = sys::get(&Build::Auto);
    let found = binaries_for(source, package, &arch, &os);
    let mut others = parts_for(source, package, &arch, &os);
    others.extend(web_for(source, package));

    if found.is_empty() && others.is_empty() {
        let mut names: Vec<_> = fs::read_dir(source).into_iter().flatten().flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        return Err(format!(
            "{package} has no binary for this machine: expected `{BINARIES}/lib{package}-{arch}-{os}.{}`, and there is: {}",
            shared_extension(&os),
            if names.is_empty() { "nothing".into() } else { names.join(", ") },
        ));
    }

    if !found.iter().any(|(path, _)| path.ends_with(format!("lib{package}-{arch}-{os}.{}", shared_extension(&os)))) {
        CompilerOutputs::log(format!("{package} has no binary for {arch}-{os}, only for other systems."));
    }

    for (path, extension) in &found {
        place(path, destination, &library_name(package, extension))
            .map_err(|e| format!("Failed to copy {}: {e}", path.display()))?;
    }
    for (path, name) in &others {
        place(path, destination, name).map_err(|e| format!("Failed to copy {}: {e}", path.display()))?;
    }
    Ok(found.len() + others.len())
}

/// `include.h.crl` becomes `<package>.h.crl`. False when the package has none.
fn install_header(repository: &Path, destination: &Path, package: &str) -> std::io::Result<bool> {
    let Some(header) = HEADER_FOLDERS.iter()
        .map(|folder| repository.join(folder).join(HEADER))
        .find(|path| path.is_file())
    else { return Ok(false) };

    place(&header, destination, &format!("{package}.h.crl"))?;
    Ok(true)
}

fn compile(path: &Path, package: &str) {
    let status =
        Command::new("carla")
            .arg("build")
            .current_dir(path)
            .status()
            .unwrap_or_else(|e| {
                CompilerOutputs::fatal(format!("Failed to run carla build: {e}"));
                unreachable!()
            });

    if !status.success() {
        CompilerOutputs::fatal(format!("carla build failed in {package}"));
        unreachable!()
    }
}

fn copy_artifacts(
    source: &Path,
    destination: &Path,
    package: &str,
) -> std::io::Result<usize> {
    let mut copied = 0;

    if !source.exists() { return Ok(0); }

    fs::create_dir_all(destination)?;

    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();

        if path.is_dir() {
            copied += copy_artifacts(
                &path,
                destination,
                package,
            )?;

            continue;
        }

        let Some(extension) = path.extension().and_then(|x| x.to_str())
        else { continue; };

        if !ARTIFACT_EXTENSIONS.contains(&extension) { continue; }

        let extension = extension.to_lowercase();

        let filename = if extension == "a" || extension == "so" {
            format!(
                "{}{}.{}",
                if package.to_lowercase().starts_with("lib") {
                    ""
                } else {
                    "lib"
                },
                package,
                extension
            )
        } else { format!("{package}.{extension}") };

        fs::copy(
            &path,
            destination.join(filename),
        )?;

        copied += 1;
    }

    Ok(copied)
}

/// What the project has to ask for in its `libs`. A library of the web is a file of JavaScript, and a `shared` too.
fn what_to_link(folder: &Path, package: &str) -> Option<&'static str> {
    let has = |extension: &str| folder.join(library_name(package, extension)).is_file() || folder.join(format!("{package}.{extension}")).is_file();
    if ["so", "dll", "dylib", "js"].iter().any(|e| has(e)) { Some("shared") } else if has("a") || has("lib") { Some("static") } else { None }
}

pub fn service(
    package: String,
    provider_literal: String,
    global: bool,
    set_up: bool,
) {
    let (_, package_name) = Provider::parse(&package);

    let provider = Provider::from(&provider_literal).unwrap_or_else(|| {
        CompilerOutputs::log("Provider was not found. Using the default (Github)");
        Provider::Github
    });

    let path = provider.clone_repository(&package, global).unwrap_or_else(|e| {
        CompilerOutputs::fatal(e);
        unreachable!()
    });

    // It was cloned just now, and left there it would stop the next try
    let give_up = |reason: String| -> ! {
        _ = fs::remove_dir_all(&path);
        CompilerOutputs::fatal(reason);
        unreachable!()
    };

    // The linker looks for the global libraries in `shared`, and `@import` in `libs`
    let (destination, headers) = if global {
        let Some(home) = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"))
        else { give_up("Can't locate the user's home directory.".into()) };
        let carla = PathBuf::from(home).join(".carla");
        (carla.join("shared"), carla.join("libs"))
    } else {
        let libs = env::current_dir()
            .unwrap_or_else(|e| give_up(format!("Can't read current directory: {e}")))
            .join("libs");
        (libs.clone(), libs)
    };

    let binaries = path.join(BINARIES);
    let copied = if binaries.is_dir() {
        install_binaries(&binaries, &destination, package_name).unwrap_or_else(|e| give_up(e))
    } else if path.join("target.eva").is_file() {
        compile(&path, &package);
        copy_artifacts(&path.join("target"), &destination, package_name).unwrap_or_else(|e| {
            CompilerOutputs::fatal(format!("Failed to copy package artifacts: {e}"));
            unreachable!()
        })
    } else {
        give_up(format!(
            "Invalid package. That repository is not a carla project: it has no `target.eva` and no `{BINARIES}` folder."
        ))
    };

    if copied == 0 {
        CompilerOutputs::log("No shared or static library artifacts were found.");
    }

    let header = install_header(&path, &headers, package_name);
    let has_header = matches!(header, Ok(true));
    match header {
        Ok(true) if global => println!("\nImport it with {}", format!("@import(\"{package_name}.h\")").cyan()),
        Ok(true) => CompilerOutputs::log(format!("Header in libs/{package_name}.h.crl")),
        Ok(false) => CompilerOutputs::log(format!("{package} has no {HEADER}, so there is no header to import.")),
        Err(e) => CompilerOutputs::fatal(format!("Failed to copy the header: {e}")),
    }

    println!(
        "\n{}",
        format!("Installed {package} ({copied} artifact(s))").green()
    );

    if set_up {
        let project = env::current_dir().unwrap_or_default();
        setup::run(&project, &setup::Package { name: package_name, kind: what_to_link(&destination, package_name), header: has_header, global });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, files: &[&str]) -> PathBuf {
        let folder = env::temp_dir().join(format!("carla-pkg-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&folder);
        for file in files {
            let path = folder.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, file).unwrap();
        }
        folder
    }

    #[test]
    fn one_binary_for_each_system() {
        let source = folder("binaries", &[
            "libfoo-x86_64-linux.so", "libfoo-x86_64-windows.dll", "libfoo-aarch64-linux.so",
            "libfoo-aarch64-android.so", "libfoo.so", "libbar-x86_64-linux.so",
        ]);
        let names = |arch, os| binaries_for(&source, "foo", arch, os).into_iter()
            .map(|(path, _)| path.file_name().unwrap().to_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(names("x86_64", "linux"), ["libfoo-x86_64-linux.so", "libfoo-x86_64-windows.dll"]);
        assert_eq!(names("x86_64", "windows"), ["libfoo-x86_64-windows.dll", "libfoo-x86_64-linux.so"]);
        // both are a `.so`: the one of this machine
        assert_eq!(names("aarch64", "android"), ["libfoo-aarch64-android.so"]);
        assert_eq!(names("aarch64", "linux"), ["libfoo-aarch64-linux.so"]);
        assert!(names("riscv64", "linux").is_empty());
        fs::remove_dir_all(source).unwrap();
    }

    #[test]
    fn the_parts_and_the_web() {
        let source = folder("parts", &[
            "libfoo-x86_64-linux.so", "libfoo-video-x86_64-linux.so", "libfoo-video-aarch64-linux.so", "libfoo-video-x86_64-windows.dll",
            "libfoobar-x-x86_64-linux.so", "foo-web.js",
        ]);
        let names = |list: Vec<(PathBuf, String)>| list.into_iter().map(|(_, name)| name).collect::<Vec<_>>();
        assert_eq!(names(parts_for(&source, "foo", "x86_64", "linux")), ["libfoo-video.so"]);
        assert_eq!(names(parts_for(&source, "foo", "x86_64", "windows")), ["libfoo-video.dll"]);
        assert!(parts_for(&source, "foo", "riscv64", "linux").is_empty());
        assert_eq!(web_for(&source, "foo").unwrap().1, "foo.js");
        assert!(web_for(&source, "bar").is_none());
        fs::remove_dir_all(source).unwrap();
    }

    #[test]
    fn the_header_gets_the_name_of_the_package() {
        let source = folder("header", &["src/include.h.crl", "lib-binaries/include.h.crl"]);
        let libs = source.join("libs");
        assert!(install_header(&source, &libs, "foo").unwrap());
        assert_eq!(fs::read_to_string(libs.join("foo.h.crl")).unwrap(), "lib-binaries/include.h.crl");
        assert_eq!(fs::read_dir(&libs).unwrap().count(), 1);
        assert!(!install_header(&libs, &libs, "foo").unwrap());
        fs::remove_dir_all(source).unwrap();
    }

    #[test]
    fn names_that_the_linker_finds() {
        assert_eq!(library_name("foo", "so"), "libfoo.so");
        assert_eq!(library_name("libfoo", "dll"), "libfoo.dll");
    }
}
