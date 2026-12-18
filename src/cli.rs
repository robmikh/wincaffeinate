use clap::Parser;

// Not yet implemented:
//   -m - `SetThreadExecutionState` doesn't have a way to prevent the disk from idle sleeping.
//   -s - We could probably implement this via `ES_AWAYMODE_REQUIRED` + querying the power state.
//   -u - `ES_USER_PRESENT` is explicitly unsupported according to MSDN.
//   utility arguments - Should be doable.

#[derive(Parser, Debug)]
#[clap(author, version, about)]
pub struct CliArgs {
    // Prevent the display from sleeping.
    #[clap(short)]
    pub display: bool,

    // Prevent the system from idle sleeping.
    #[clap(short)]
    pub idle: bool,

    // Specifies the timeout value in seconds for which to prevent the system from sleeping/keeping the display on.
    #[clap(short)]
    pub timeout: Option<u32>,

    // Wait for the process with the specified pid to exit.
    #[clap(short)]
    pub wait: Option<u32>,

    pub utility: Option<String>,
    pub command_arguments: Vec<String>,
}
