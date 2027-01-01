#[allow(unused_imports)]
use crate::{command, command_fn, terminal::Command, versions::FIRST_VERSION_EVER};

pub const CARLA_VERSION: &'static str = "27.0";
/// How much it can be trusted: the language doesn't break what works anymore without a good reason, and it still has gaps.
pub const CARLA_STATUS: &'static str = "stable-beta";
const CARLA_PS: &'static str = "The first stable release";

command_fn!(version(args) {} => {
     println!("carla version {CARLA_VERSION} {CARLA_STATUS} ({CARLA_PS})");
});

pub const VERSION: Command = command! {
    name: "version",
    description: "Show the installed Carla compiler version",
    since: FIRST_VERSION_EVER,
    example: "",
    flags: {},
    function: version,
};
